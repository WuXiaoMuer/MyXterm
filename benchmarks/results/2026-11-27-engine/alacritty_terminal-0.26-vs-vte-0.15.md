| Corpus | Size | MB/s (median of 5) | min | max |
|---|---|---|---|---|
| ascii.bin | 64 MiB | **166** | 159 | 168 |
| sgr.bin | 64 MiB | **169** | 166 | 171 |
| unicode.bin | 64 MiB | **95** | 94 | 95 |
| scroll.bin | 64 MiB | **175** | 171 | 175 |
| longlines.bin | 64 MiB | **173** | 171 | 174 |

| Corpus | bare vte parser MB/s (median of 5) |
|---|---|
| ascii.bin | **1032** |
| sgr.bin | **344** |
| unicode.bin | **300** |
| scroll.bin | **890** |
| longlines.bin | **1041** |

Scrollback: 99961 history lines (+40 screen) at 120 cols, line length 98 chars: live heap 280.9 MiB → 281.1 MiB per 100k lines (budget ≤ 25 MB, fail > 60 MB); cell size 24 bytes
