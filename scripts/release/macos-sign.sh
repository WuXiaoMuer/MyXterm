#!/usr/bin/env bash
# Developer ID signing and notarization of MyXterm.app and its .dmg (docs/release/SIGNING.md).
# Plain shell and the Xcode tools only; called step by step from .github/workflows/release-build.yml.
#
#   macos-sign.sh keychain-setup          import the .p12 into a temporary keychain; exports the identity hash
#   macos-sign.sh sign-app   <MyXterm.app>   nested code first (helpers, dylibs), then the bundle; verifies
#   macos-sign.sh sign-dmg   <file.dmg>      signs the disk image
#   macos-sign.sh notarize   <app|dmg>       notarytool submit --wait; prints the notary log on failure
#   macos-sign.sh staple     <app|dmg>       stapler staple + validate
#   macos-sign.sh verify-app <MyXterm.app>   codesign --verify --deep --strict + spctl (Notarized Developer ID)
#   macos-sign.sh verify-dmg <file.dmg>      codesign --verify + spctl -t install (Notarized Developer ID)
#   macos-sign.sh cleanup                 deletes the keychain and the key files (run it always)
#
# Inputs (environment): MACOS_CERT_P12_BASE64, MACOS_CERT_PASSWORD, APPLE_TEAM_ID (keychain-setup);
# ASC_KEY_ID, ASC_ISSUER_ID, ASC_KEY_P8_BASE64 (notarize). State between steps: MACOS_SIGN_KEYCHAIN and
# MACOS_SIGN_IDENTITY (the certificate's SHA-1 hash, not a secret), written to $GITHUB_ENV when it exists.
# Secrets are never echoed, never put on a command line except `security import -P` (an ephemeral runner), and the
# files that hold them are created mode 600 under $RUNNER_TEMP and removed by `cleanup`.
#
# No entitlements: neither MyXterm nor myxterm-rdp-engine JITs, loads unsigned code, reads DYLD_* variables or sends
# Apple events (the clipboard helper runs Apple's own /usr/bin/osascript as a child process, which the hardened
# runtime of the parent does not restrict). Add an entitlements file only for an engine shown to need one.
#
# Local test hook: MACOS_SIGN_TEST_UNTRUSTED=1 accepts an identity the system does not trust (a self-signed test
# certificate) and skips the Apple intermediate check. Never set it in CI.
set -euo pipefail

tmp="${RUNNER_TEMP:-${TMPDIR:-/tmp}}"
keychain_default="$tmp/myxterm-signing.keychain-db"

die() { echo "::error::$*" >&2; exit 1; }
need() { [[ -n "${!1:-}" ]] || die "$1 is not set"; }
export_var() {   # NAME VALUE: for this shell and later workflow steps
  export "$1=$2"
  if [[ -n "${GITHUB_ENV:-}" ]]; then echo "$1=$2" >> "$GITHUB_ENV"; fi
}
identity() { need MACOS_SIGN_IDENTITY; need MACOS_SIGN_KEYCHAIN; }

keychain_setup() {
  need MACOS_CERT_P12_BASE64; need MACOS_CERT_PASSWORD; need APPLE_TEAM_ID
  [[ "$APPLE_TEAM_ID" =~ ^[A-Z0-9]{10}$ ]] || die "APPLE_TEAM_ID must be a 10-character Team ID"
  local kc="${MACOS_SIGN_KEYCHAIN:-$keychain_default}" pw p12
  pw=$(openssl rand -hex 32)   # random, lives only in this process; the keychain is deleted at the end of the job
  umask 077
  p12="$tmp/myxterm-signing.p12"
  security delete-keychain "$kc" 2>/dev/null || true
  security create-keychain -p "$pw" "$kc"
  security set-keychain-settings -lut 3600 "$kc"
  security unlock-keychain -p "$pw" "$kc"
  printf '%s' "$MACOS_CERT_P12_BASE64" | base64 --decode > "$p12"
  security import "$p12" -k "$kc" -f pkcs12 -P "$MACOS_CERT_PASSWORD" -T /usr/bin/codesign -T /usr/bin/security > /dev/null
  rm -f "$p12"
  # Lets codesign use the key without a UI prompt.
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$pw" "$kc" > /dev/null
  # Add the keychain to the user search list (codesign and the chain builder look there), keeping the others.
  local existing=()
  while IFS= read -r line; do
    line="${line#"${line%%[![:space:]]*}"}"; line="${line//\"/}"
    [[ -n "$line" && "$line" != "$kc" ]] && existing+=("$line")
  done < <(security list-keychains -d user)
  security list-keychains -d user -s "$kc" ${existing[@]+"${existing[@]}"}
  export_var MACOS_SIGN_KEYCHAIN "$kc"

  # The identity by hash, never by name: exactly one Developer ID Application certificate of our team.
  local flag=(-v) hashes
  [[ "${MACOS_SIGN_TEST_UNTRUSTED:-}" == 1 ]] && flag=()
  hashes=$(security find-identity ${flag[@]+"${flag[@]}"} -p codesigning "$kc" \
    | awk -v team="($APPLE_TEAM_ID)" 'index($0, "\"Developer ID Application: ") && index($0, team "\"") { print $2 }' | sort -u)
  [[ -n "$hashes" ]] || { security find-identity -p codesigning "$kc" | sed 's/^/  /'; die "no valid 'Developer ID Application: … ($APPLE_TEAM_ID)' identity in the .p12"; }
  [[ $(wc -l <<< "$hashes") -eq 1 ]] || die "more than one Developer ID Application identity in the .p12"
  export_var MACOS_SIGN_IDENTITY "$hashes"
  echo "signing identity: $hashes ($(security find-identity -p codesigning "$kc" | grep -F "$hashes" | head -1 | sed 's/.*"\(.*\)"/\1/'))"

  # codesign embeds the chain it can build. The Developer ID G2 intermediate is usually on the runner; if not, take
  # Apple's copy and accept it only if it chains to a root the system trusts.
  if [[ "${MACOS_SIGN_TEST_UNTRUSTED:-}" != 1 ]] && ! security find-certificate -c "Developer ID Certification Authority" > /dev/null 2>&1; then
    local ca="$tmp/DeveloperIDG2CA.cer"
    curl -fsSL --proto '=https' --tlsv1.2 -o "$ca" https://www.apple.com/certificateauthority/DeveloperIDG2CA.cer
    security verify-cert -c "$ca" -p basic > /dev/null || die "the downloaded Developer ID intermediate does not chain to a trusted root"
    openssl x509 -inform DER -in "$ca" -noout -subject | grep -q 'Developer ID Certification Authority' || die "unexpected intermediate certificate"
    security import "$ca" -k "$kc" > /dev/null
    rm -f "$ca"
    echo "imported the Developer ID G2 intermediate"
  fi
}

cs() { codesign --force --options runtime --timestamp --keychain "$MACOS_SIGN_KEYCHAIN" --sign "$MACOS_SIGN_IDENTITY" "$@"; }

is_macho() { file -b "$1" | grep -q '^Mach-O'; }

sign_app() {
  identity
  local app="${1:?app path}" main
  [[ -d "$app/Contents/MacOS" ]] || die "$app is not an app bundle"
  main=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")
  [[ -f "$app/Contents/MacOS/$main" ]] || die "main executable $main missing"
  # Nested code, deepest paths first: helper engines in Contents/MacOS, dylibs anywhere. The main executable is
  # signed as part of the bundle. No --deep (Apple advises against it for signing).
  local f n=0
  while IFS= read -r f; do
    [[ "$f" == "$app/Contents/MacOS/$main" ]] && continue
    if [[ "$f" == *.dylib ]] || is_macho "$f"; then
      cs --prefix org.myxterm. "$f"; echo "signed $f"; n=$((n + 1))
    fi
  done < <(find "$app/Contents" -type f | awk -F/ '{ print NF "\t" $0 }' | sort -rn -k1,1 | cut -f2-)
  cs "$app"
  echo "signed $app ($n nested)"
  codesign --verify --deep --strict --verbose=2 "$app"
  check_signature "$app"
  while IFS= read -r f; do
    if is_macho "$f"; then check_signature "$f"; fi
  done < <(find "$app/Contents/MacOS" -type f)
}

# Hardened runtime, secure timestamp, our identity: on the bundle and on every executable in it.
check_signature() {
  local info
  info=$(codesign -dvv "$1" 2>&1)
  grep -q 'flags=.*runtime' <<< "$info" || die "$1: hardened runtime flag missing"
  grep -q '^Timestamp=' <<< "$info" || die "$1: no secure timestamp"
  grep -q '^Authority=Developer ID Application: .*('"${APPLE_TEAM_ID:?}"')$' <<< "$info" || die "$1: not signed by our Developer ID"
  if [[ "${MACOS_SIGN_TEST_UNTRUSTED:-}" != 1 ]]; then
    grep -q "^TeamIdentifier=$APPLE_TEAM_ID$" <<< "$info" || die "$1: TeamIdentifier is not $APPLE_TEAM_ID"
  fi
  if codesign -d --entitlements - "$1" 2>/dev/null | grep -q '<key>'; then die "$1: carries entitlements (none are needed)"; fi
}

sign_dmg() {
  identity
  local dmg="${1:?dmg path}"
  codesign --force --timestamp --keychain "$MACOS_SIGN_KEYCHAIN" --sign "$MACOS_SIGN_IDENTITY" "$dmg"
  codesign --verify --strict --verbose=2 "$dmg"
  echo "signed $dmg"
}

notarize() {
  need ASC_KEY_ID; need ASC_ISSUER_ID; need ASC_KEY_P8_BASE64
  local target="${1:?app or dmg}" submit key out id status
  umask 077
  key="$tmp/AuthKey_notary.p8"
  printf '%s' "$ASC_KEY_P8_BASE64" | base64 --decode > "$key"
  submit="$target"
  if [[ -d "$target" ]]; then   # an .app goes up as a zip (ditto keeps the bundle's structure and signatures)
    submit="$tmp/$(basename "$target").notarize.zip"
    rm -f "$submit"
    ditto -c -k --sequesterRsrc --keepParent "$target" "$submit"
  fi
  out="$tmp/notary-submit.json"
  local auth=(--key "$key" --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID")
  echo "notarizing $(basename "$target") …"
  set +e
  xcrun notarytool submit "$submit" "${auth[@]}" --wait --timeout 30m --output-format json > "$out"
  local rc=$?
  set -e
  cat "$out"; echo
  id=$(plutil -extract id raw -o - "$out" 2>/dev/null || true)
  status=$(plutil -extract status raw -o - "$out" 2>/dev/null || true)
  [[ "$submit" != "$target" ]] && rm -f "$submit"
  if [[ $rc -ne 0 || "$status" != Accepted ]]; then
    if [[ -n "$id" ]]; then
      echo "--- notary log for $id"
      xcrun notarytool log "$id" "${auth[@]}" || true
    fi
    rm -f "$key"
    die "notarization of $(basename "$target") failed (status '${status:-none}', exit $rc)"
  fi
  # The log is worth keeping even on success: it lists warnings that become errors later.
  xcrun notarytool log "$id" "${auth[@]}" || true
  rm -f "$key"
  echo "notarized $(basename "$target") ($id)"
}

staple() {
  local target="${1:?app or dmg}"
  xcrun stapler staple "$target"
  xcrun stapler validate "$target"
}

verify_app() {
  local app="${1:?app path}" out
  codesign --verify --deep --strict --verbose=2 "$app"
  out=$(spctl -a -vv -t exec "$app" 2>&1) || { echo "$out"; die "Gatekeeper rejects $app"; }
  echo "$out"
  grep -q 'source=Notarized Developer ID' <<< "$out" || die "$app is not accepted as Notarized Developer ID"
  xcrun stapler validate "$app"
}

verify_dmg() {
  local dmg="${1:?dmg path}" out
  codesign --verify --strict --verbose=2 "$dmg"
  out=$(spctl -a -vv -t install "$dmg" 2>&1) || { echo "$out"; die "Gatekeeper rejects $dmg"; }
  echo "$out"
  grep -q 'source=Notarized Developer ID' <<< "$out" || die "$dmg is not accepted as Notarized Developer ID"
  xcrun stapler validate "$dmg"
}

cleanup() {
  local kc="${MACOS_SIGN_KEYCHAIN:-$keychain_default}"
  rm -f "$tmp/myxterm-signing.p12" "$tmp/AuthKey_notary.p8" "$tmp/notary-submit.json"
  if [[ -e "$kc" ]]; then
    security delete-keychain "$kc" || rm -f "$kc"
    echo "deleted the signing keychain"
  fi
}

cmd="${1:-}"; shift || true
case "$cmd" in
  keychain-setup) keychain_setup ;;
  sign-app) sign_app "$@" ;;
  sign-dmg) sign_dmg "$@" ;;
  notarize) notarize "$@" ;;
  staple) staple "$@" ;;
  verify-app) verify_app "$@" ;;
  verify-dmg) verify_dmg "$@" ;;
  cleanup) cleanup ;;
  *) die "usage: $0 keychain-setup|sign-app|sign-dmg|notarize|staple|verify-app|verify-dmg|cleanup [path]" ;;
esac
