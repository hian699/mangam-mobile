#!/usr/bin/env bash
# Run on the macOS CI runner after building the device app.
set -euo pipefail
umask 077

: "${IOS_CERTIFICATE_P12_BASE64:?Set this secret in the ios-signing environment}"
: "${IOS_CERTIFICATE_PASSWORD:?Set this secret in the ios-signing environment}"
: "${IOS_PROVISIONING_PROFILE_BASE64:?Set this secret in the ios-signing environment}"

app=target/mobile-ios/aarch64-apple-ios/HienTruyen.app
test -x "$app/hien-truyen-reader"
bundle_id=online.hientruyen.reader
work=$(mktemp -d "${RUNNER_TEMP:?}/hien-ios.XXXXXX")
keychain="$work/build.keychain-db"
installed_profile=
original_keychains=()

cleanup() {
  if [[ -n "$installed_profile" ]]; then
    rm -f "$installed_profile"
  fi
  if [[ -n ${original_keychains[0]:-} ]]; then
    security list-keychains -d user -s "${original_keychains[@]}" || true
  fi
  security delete-keychain "$keychain" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT

printf '%s' "$IOS_CERTIFICATE_P12_BASE64" | base64 --decode > "$work/certificate.p12"
printf '%s' "$IOS_PROVISIONING_PROFILE_BASE64" | base64 --decode > "$work/app.mobileprovision"
unset IOS_CERTIFICATE_P12_BASE64 IOS_PROVISIONING_PROFILE_BASE64
security cms -D -i "$work/app.mobileprovision" -o "$work/profile.plist"
plist_value() {
  /usr/libexec/PlistBuddy -c "Print $1" "$work/profile.plist"
}
team_id=$(plist_value ':TeamIdentifier:0')
profile_id=$(plist_value ':UUID')
prefix=$(plist_value ':ApplicationIdentifierPrefix:0')
if [[ ! "$team_id" =~ ^[A-Z0-9]{10}$ || ! "$profile_id" =~ ^[[:xdigit:]-]{36}$ ]]; then
  printf '%s\n' 'Invalid Apple team ID or provisioning profile UUID.' >&2
  exit 1
fi
if [[ $(plist_value ':Entitlements:application-identifier') != "$prefix.$bundle_id" ]] ||
   [[ $(plist_value ':Entitlements:get-task-allow') != false ]] ||
   ! plist_value ':ProvisionedDevices:0' >/dev/null 2>&1; then
  printf 'Use an ad hoc distribution profile for %s with registered devices.\n' "$bundle_id" >&2
  exit 1
fi

keychain_password=$(openssl rand -hex 32)
keychains=$(security list-keychains -d user)
while IFS='"' read -r _ path _; do
  if [[ -n "$path" ]]; then
    original_keychains+=("$path")
  fi
done <<< "$keychains"
security create-keychain -p "$keychain_password" "$keychain"
security set-keychain-settings -lut 3600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"
security import "$work/certificate.p12" -k "$keychain" -f pkcs12 \
  -P "$IOS_CERTIFICATE_PASSWORD" -T /usr/bin/codesign -T /usr/bin/security
unset IOS_CERTIFICATE_PASSWORD
security set-key-partition-list -S apple-tool:,apple: -s -k "$keychain_password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain" ${original_keychains[@]+"${original_keychains[@]}"}

mkdir -p "$work/Payload"
ditto "$app" "$work/Payload/HienTruyen.app"
app="$work/Payload/HienTruyen.app"
cp "$work/app.mobileprovision" "$app/embedded.mobileprovision"
/usr/libexec/PlistBuddy -x -c 'Print :Entitlements' "$work/profile.plist" > "$work/entitlements.plist"
identity=$(security find-identity -v -p codesigning "$keychain" | awk '/Apple Distribution/ {print $2; exit}')
test -n "$identity"
codesign --force --sign "$identity" --keychain "$keychain" --entitlements "$work/entitlements.plist" "$app"
codesign --verify --strict "$app"
archive="$PWD/hien-truyen-ios-ad-hoc.ipa"
ditto -c -k --keepParent "$work/Payload" "$archive"
