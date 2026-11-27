#!/bin/sh
# Usage: entrypoint.sh <profile>   (profile = file name in /etc/ssh/fixtures without .conf)
# Test credentials below are fixtures, not secrets (see README.md).
set -eu
PROFILE="${1:-modern}"
ssh-keygen -A >/dev/null 2>&1

add_user() {
  id "$1" >/dev/null 2>&1 || useradd -m -s /bin/bash "$1"
  echo "$1:$2" | chpasswd
  install -d -m 0700 -o "$1" -g "$1" "/home/$1/.ssh"
  if [ -f /fixture-keys/client_ed25519.pub ]; then
    install -m 0600 -o "$1" -g "$1" /fixture-keys/client_ed25519.pub "/home/$1/.ssh/authorized_keys"
  fi
}
add_user tester tester-password
add_user mfa mfa-password

# Fixed TOTP secret for the MFA fixture (RFC 6238 test-style secret, public on purpose).
cat > /home/mfa/.google_authenticator <<'TOTP'
JBSWY3DPEHPK3PXP
" RATE_LIMIT 50 30
" WINDOW_SIZE 17
" DISALLOW_REUSE
" TOTP_AUTH
TOTP
chown mfa:mfa /home/mfa/.google_authenticator && chmod 0400 /home/mfa/.google_authenticator
if [ "$PROFILE" = kbdint ]; then
  cp /etc/pam.d/sshd /etc/pam.d/sshd.orig
  { echo 'auth required pam_google_authenticator.so nullok'; cat /etc/pam.d/sshd.orig; } > /etc/pam.d/sshd
fi

# Certificate profile: trust the fixture user CA, present a CA-signed host key.
if [ "$PROFILE" = cert ] && [ -f /fixture-keys/user_ca.pub ]; then
  cp /fixture-keys/user_ca.pub /etc/ssh/user_ca.pub
fi

# Sizable test files for transfer benchmarks (sparse, so they're cheap to create).
install -d -o tester -g tester /home/tester/data
[ -f /home/tester/data/64M.bin ] || head -c 67108864 /dev/urandom > /home/tester/data/64M.bin
chown tester:tester /home/tester/data/64M.bin
for i in $(seq 1 200); do head -c 4096 /dev/urandom > /home/tester/data/small_$i.bin; done
chown -R tester:tester /home/tester/data

# Optional emulated latency (requires NET_ADMIN).
if [ -n "${NETEM_DELAY:-}" ]; then
  tc qdisc add dev eth0 root netem delay "$NETEM_DELAY" || echo "netem unavailable"
fi

exec /usr/sbin/sshd -D -e -f "/etc/ssh/fixtures/${PROFILE}.conf"
