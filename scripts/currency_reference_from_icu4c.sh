#!/usr/bin/env bash
# Writes the reference `corvid-currency` is held to: how ICU4C formats money
# in every locale and every currency.
#
#   scripts/currency_reference_from_icu4c.sh <work-dir> <cldr-json-full.zip> \
#     > crates/corvid-currency/tests/fixtures/icu4c-currency-reference.txt
#
# <work-dir> is an empty folder outside the repository; ICU4C is downloaded
# and unpacked there, and nothing in it is committed. <cldr-json-full.zip> is
# the CLDR release scripts/currency_table_from_cldr.py is pinned to, which
# gives the locales and the currencies.
#
# It needs Linux on x86-64 with g++, curl and python3. The ICU4C is the
# official build of the release named below for Ubuntu 24.04, checked against
# the SHA-256 below. That release carries the same CLDR release as Corvid's
# table, which is the point: nothing in the reference then differs from
# Corvid because the data is older or newer. To move both to a new CLDR,
# change the pins here and in currency_table_from_cldr.py together.
set -euo pipefail

ICU_VERSION="79.1"
ICU_URL="https://github.com/unicode-org/icu/releases/download/release-79.1/icu4c-79.1-Ubuntu24.04-x64.tgz"
ICU_SHA256="9ceb5bd2f8f876972ac2a48f6471ab10be45cf98d7d5db6d9fce055f4840e47f"

if [ "$#" -ne 2 ]; then
  echo "usage: $0 <work-dir> <cldr-json-full.zip>" >&2
  exit 2
fi
work="$1"
cldr_zip="$2"
here="$(cd "$(dirname "$0")" && pwd)"

mkdir -p "$work"
archive="$work/icu4c-$ICU_VERSION.tgz"
[ -f "$archive" ] || curl -sSfL -o "$archive" "$ICU_URL"
echo "$ICU_SHA256  $archive" | sha256sum --check --quiet >&2
[ -d "$work/icu" ] || tar -xzf "$archive" -C "$work"
icu="$work/icu/usr/local"

python3 -I "$here/currency_table_from_cldr.py" locales "$cldr_zip" > "$work/locales.txt"
python3 -I "$here/currency_table_from_cldr.py" currencies "$cldr_zip" > "$work/currencies.txt"

g++ -std=c++17 -O1 -I"$icu/include" "$here/currency_reference_from_icu4c.cpp" \
  -L"$icu/lib" -licui18n -licuuc -licudata -o "$work/currency_reference"
LD_LIBRARY_PATH="$icu/lib" "$work/currency_reference" "$work/locales.txt" "$work/currencies.txt"
