#!/usr/bin/env bash
set -euo pipefail

probe=$(cd "$(dirname "$0")" && pwd -P)
upstream="$probe/../target/gpui-kit-mobile-upstream"
patches=("$probe/android-gpui-pre-0.3.16.patch" "$probe/android-window-insets.patch")
revision=7548ebc4b24f00494af9976af8852c7163ded9ce

new_checkout=0
if [[ ! -d "$upstream/.git" ]]; then
    git clone --no-checkout --filter=blob:none https://github.com/longbridge/gpui-mobile.git "$upstream"
    new_checkout=1
fi

# Scope the Git Bash ownership exception to this generated checkout.
absolute=$(cd "$upstream" && { pwd -W 2>/dev/null || pwd -P; })
backend_git() {
    git -c "safe.directory=$absolute" -C "$upstream" "$@"
}

if [[ $new_checkout == 1 ]]; then
    backend_git checkout --detach "$revision"
fi
if [[ $(backend_git rev-parse HEAD) != "$revision" ]]; then
    printf 'Expected gpui-mobile revision %s in %s; leaving checkout unchanged.\n' "$revision" "$upstream" >&2
    exit 1
fi
for patch in "${patches[@]}"; do
    if ! backend_git apply --reverse --check "$patch" 2>/dev/null; then
        backend_git apply --check "$patch"
        backend_git apply "$patch"
    fi
done
