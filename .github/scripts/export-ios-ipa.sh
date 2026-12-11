#!/usr/bin/env bash
# Run on the macOS CI runner after Parallax has generated the Xcode project.
set -euo pipefail
umask 077

: "${IOS_CERTIFICATE_P12_BASE64:?Set this secret in the ios-signing environment}"
: "${IOS_CERTIFICATE_PASSWORD:?Set this secret in the ios-signing environment}"
: "${IOS_PROVISIONING_PROFILE_BASE64:?Set this secret in the ios-signing environment}"

project=target/parallax/ios/mangam-mobile/Runner.xcodeproj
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

profiles_dir="$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"
mkdir -p "$profiles_dir"
profile_path="$profiles_dir/$profile_id.mobileprovision"
if [[ ! -e "$profile_path" ]]; then
  install -m 600 "$work/app.mobileprovision" "$profile_path"
  installed_profile="$profile_path"
fi

xcodebuild -project "$project" -scheme Runner -configuration Release \
  -destination 'generic/platform=iOS' -archivePath "$work/Runner.xcarchive" \
  CODE_SIGNING_ALLOWED=YES CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY='Apple Distribution' \
  DEVELOPMENT_TEAM="$team_id" PROVISIONING_PROFILE_SPECIFIER="$profile_id" \
  SKIP_INSTALL=NO archive

# Xcode's current name for ad hoc export is release-testing.
export_options="$work/ExportOptions.plist"
plutil -create xml1 "$export_options"
plutil -insert method -string release-testing "$export_options"
plutil -insert signingStyle -string manual "$export_options"
plutil -insert signingCertificate -string 'Apple Distribution' "$export_options"
plutil -insert teamID -string "$team_id" "$export_options"
plutil -insert provisioningProfiles -dictionary "$export_options"
# PlistBuddy treats dots in the bundle identifier as literal dictionary-key characters.
/usr/libexec/PlistBuddy -c "Add :provisioningProfiles:$bundle_id string $profile_id" "$export_options"

xcodebuild -exportArchive -archivePath "$work/Runner.xcarchive" \
  -exportPath "$work/export" -exportOptionsPlist "$export_options"

shopt -s nullglob
ipas=("$work/export/"*.ipa)
if [[ ${#ipas[@]} -ne 1 ]]; then
  printf '%s\n' 'Expected exactly one exported IPA.' >&2
  exit 1
fi
unzip -q "${ipas[0]}" 'Payload/*' -d "$work/verify"
apps=("$work/verify/Payload/"*.app)
if [[ ${#apps[@]} -ne 1 ]]; then
  printf '%s\n' 'Expected exactly one app in the IPA payload.' >&2
  exit 1
fi
test -s "${apps[0]}/embedded.mobileprovision"
codesign --verify --deep --strict "${apps[0]}"
cp "${ipas[0]}" hien-truyen-ios-ad-hoc.ipa
