#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "$0")" && pwd)"
project_dir="$(cd "$script_dir/.." && pwd)"
cd "$project_dir"

install_apk=false
launch_app=false
install_only=false
verbose=false
device_serial="${READWISE_ANDROID_SERIAL:-${ANDROID_SERIAL:-}}"
android_abi="${READWISE_ANDROID_ABI:-arm64-v8a}"
package_format="${READWISE_ANDROID_FORMAT:-apk}"
release_keystore="${READWISE_ANDROID_KEYSTORE:-}"
key_alias="${READWISE_ANDROID_KEY_ALIAS:-}"
keystore_password="${NSH_KEYSTORE_PASSWORD:-${READWISE_ANDROID_KEYSTORE_PASS:-}}"

usage() {
    cat <<'EOF'
Usage: scripts/package_android.sh [options]

Package ReadWise (NSH) for Android into target/dist/ and optionally install & launch
on a connected Android phone via adb.

Options:
  --install                   Install the signed APK onto a connected Android device via adb
  --launch                    Launch ReadWise on the device after installing (implies --install)
  --install-only              Skip building and install the existing dist APK (implies --install)
  --serial <id>               Target Android device serial (or set READWISE_ANDROID_SERIAL)
  --abi <abi>                 Target ABI: arm64-v8a (default), armeabi-v7a, x86_64, or comma list
                              (also accepts 'aarch64' as an alias for 'arm64-v8a')
  --format <apk|aab>          Output format: apk (default) or aab (Play Store bundle)
  --keystore <path>           Release keystore path (or set READWISE_ANDROID_KEYSTORE)
  --key-alias <alias>         Key alias in keystore (or set READWISE_ANDROID_KEY_ALIAS)
  --keystore-password <pass>  Keystore password (or set NSH_KEYSTORE_PASSWORD)
  -v, --verbose               Show verbose nsh / cargo build output
  -h, --help                  Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --install)
            install_apk=true
            shift
            ;;
        --launch)
            install_apk=true
            launch_app=true
            shift
            ;;
        --install-only)
            install_apk=true
            install_only=true
            shift
            ;;
        --serial)
            if [[ $# -lt 2 ]]; then
                echo "--serial requires a device serial argument" >&2
                exit 1
            fi
            device_serial="$2"
            shift 2
            ;;
        --serial=*)
            device_serial="${1#*=}"
            shift
            ;;
        --abi)
            if [[ $# -lt 2 ]]; then
                echo "--abi requires an ABI argument" >&2
                exit 1
            fi
            android_abi="$2"
            shift 2
            ;;
        --abi=*)
            android_abi="${1#*=}"
            shift
            ;;
        --format)
            if [[ $# -lt 2 ]]; then
                echo "--format requires apk or aab" >&2
                exit 1
            fi
            package_format="$2"
            shift 2
            ;;
        --format=*)
            package_format="${1#*=}"
            shift
            ;;
        --keystore)
            if [[ $# -lt 2 ]]; then
                echo "--keystore requires a path argument" >&2
                exit 1
            fi
            release_keystore="$2"
            shift 2
            ;;
        --keystore=*)
            release_keystore="${1#*=}"
            shift
            ;;
        --key-alias)
            if [[ $# -lt 2 ]]; then
                echo "--key-alias requires an alias argument" >&2
                exit 1
            fi
            key_alias="$2"
            shift 2
            ;;
        --key-alias=*)
            key_alias="${1#*=}"
            shift
            ;;
        --keystore-password)
            if [[ $# -lt 2 ]]; then
                echo "--keystore-password requires a password argument" >&2
                exit 1
            fi
            keystore_password="$2"
            shift 2
            ;;
        --keystore-password=*)
            keystore_password="${1#*=}"
            shift
            ;;
        -v|--verbose)
            verbose=true
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

# Normalize makepad-style ABI alias (`aarch64` -> `arm64-v8a`).
android_abi="${android_abi//aarch64/arm64-v8a}"

if [[ "$package_format" != "apk" && "$package_format" != "aab" ]]; then
    echo "Unsupported --format '$package_format' (expected apk or aab)" >&2
    exit 1
fi

# Ensure rustup's cargo/rustc/nsh (which have Android targets installed) take
# precedence over any Homebrew/system rustc in PATH.
if [[ -d "$HOME/.cargo/bin" ]]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi
unset RUSTC CARGO

if ! command -v nsh >/dev/null 2>&1; then
    echo "Could not find 'nsh' CLI in PATH. Install nsh first." >&2
    exit 1
fi

read_nsh_json_field() {
    local field="$1"
    python3 - "$project_dir/nsh.json" "$field" <<'PY'
import json, sys
with open(sys.argv[1], "r", encoding="utf-8") as f:
    data = json.load(f)
val = data.get(sys.argv[2], "")
print("" if val is None else val)
PY
}

app_name="$(read_nsh_json_field name)"
android_package="$(read_nsh_json_field id)"
app_version="$(read_nsh_json_field version)"
app_name="${app_name:-ReadWise}"
android_package="${android_package:-org.ohmycloud.readwise.nsh}"
app_version="${app_version:-1.0.0}"
android_activity="$android_package/com.longbridge.nsh.AppActivity"

abi_slug="${android_abi//,/_}"
dist_dir="$project_dir/target/dist"
dist_artifact="$dist_dir/${app_name}-android-${abi_slug}-${app_version}.${package_format}"
nsh_out_dir="$project_dir/.nsh/out"
nsh_artifact="$nsh_out_dir/${app_name}.${package_format}"

locate_android_sdk_dir() {
    local candidate
    for candidate in \
        "${READWISE_ANDROID_SDK_PATH:-}" \
        "${ANDROID_HOME:-}" \
        "${ANDROID_SDK_ROOT:-}" \
        "$HOME/Library/Android/sdk" \
        "$HOME/Android/Sdk" \
        "$project_dir/../babeldoc-studio/tmp/android-sdk"; do
        if [[ -n "$candidate" && -d "$candidate/ndk" && -d "$candidate/platforms" ]]; then
            (cd "$candidate" && pwd)
            return 0
        fi
    done

    local search_root android_jar_guess=""
    for search_root in \
        "$HOME/.makepad" \
        "$project_dir/../readwise-makepad/target/release-tools" \
        "$HOME/.cargo/git/checkouts"; do
        [[ -d "$search_root" ]] || continue
        android_jar_guess="$(find "$search_root" -type f \
            -path '*/android_33_*/platforms/*/android.jar' \
            -print -quit 2>/dev/null || true)"
        if [[ -n "$android_jar_guess" ]]; then
            dirname "$(dirname "$(dirname "$android_jar_guess")")"
            return 0
        fi
    done
    return 1
}

locate_android_ndk_dir() {
    local sdk_dir="$1"
    local candidate
    for candidate in \
        "${ANDROID_NDK_HOME:-}" \
        "${ANDROID_NDK_ROOT:-}" \
        "${NDK_HOME:-}"; do
        if [[ -n "$candidate" && -d "$candidate/toolchains/llvm/prebuilt" ]]; then
            (cd "$candidate" && pwd)
            return 0
        fi
    done
    if [[ -n "$sdk_dir" && -d "$sdk_dir/ndk" ]]; then
        local newest_ndk=""
        newest_ndk="$(ls -1d "$sdk_dir/ndk"/* 2>/dev/null | sort -V | tail -n 1 || true)"
        if [[ -n "$newest_ndk" && -d "$newest_ndk/toolchains/llvm/prebuilt" ]]; then
            (cd "$newest_ndk" && pwd)
            return 0
        fi
    fi
    return 1
}

locate_adb_bin() {
    local sdk_dir="${1:-}"
    if [[ -n "$sdk_dir" && -x "$sdk_dir/platform-tools/adb" ]]; then
        printf '%s\n' "$sdk_dir/platform-tools/adb"
        return 0
    fi
    if command -v adb >/dev/null 2>&1; then
        command -v adb
        return 0
    fi
    local candidate
    for candidate in \
        "$HOME/Library/Android/sdk/platform-tools/adb" \
        "$HOME/Android/Sdk/platform-tools/adb" \
        "$project_dir/../babeldoc-studio/tmp/android-sdk/platform-tools/adb" \
        "$HOME/.noir/tools/platform-tools/adb" \
        "$HOME/Library/Application Support/AndroidAdCleaner/platform-tools/adb"; do
        if [[ -x "$candidate" ]]; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    return 1
}

ensure_rust_targets() {
    if ! command -v rustup >/dev/null 2>&1; then
        return 0
    fi
    local installed
    installed="$(rustup target list --installed 2>/dev/null || true)"
    local IFS=','
    local abi target
    for abi in $android_abi; do
        case "$abi" in
            arm64-v8a) target="aarch64-linux-android" ;;
            armeabi-v7a) target="armv7-linux-androideabi" ;;
            x86_64) target="x86_64-linux-android" ;;
            *)
                echo "Unsupported Android ABI '$abi' (expected arm64-v8a, armeabi-v7a, or x86_64)" >&2
                exit 1
                ;;
        esac
        if ! grep -qx "$target" <<<"$installed"; then
            echo "Rust target '$target' is not installed; installing via rustup..."
            rustup target add "$target"
        fi
    done
}

install_apk_to_device() {
    local apk_path="$1"
    if [[ ! -f "$apk_path" ]]; then
        echo "APK not found for install: $apk_path" >&2
        exit 1
    fi
    local sdk_dir=""
    sdk_dir="$(locate_android_sdk_dir || true)"
    local adb_bin=""
    if ! adb_bin="$(locate_adb_bin "$sdk_dir")"; then
        echo "Could not locate adb; install Android platform-tools or set READWISE_ANDROID_SDK_PATH" >&2
        exit 1
    fi

    local -a adb_cmd=("$adb_bin")
    if [[ -n "$device_serial" ]]; then
        adb_cmd+=(-s "$device_serial")
    else
        local -a connected=()
        while IFS= read -r serial; do
            [[ -n "$serial" ]] && connected+=("$serial")
        done < <("$adb_bin" devices | awk 'NR > 1 && $2 == "device" { print $1 }')
        if [[ ${#connected[@]} -eq 0 ]]; then
            echo "No authorized Android device found via $adb_bin devices." >&2
            echo "Enable USB debugging and authorize this computer on the phone, then retry." >&2
            exit 1
        elif [[ ${#connected[@]} -gt 1 ]]; then
            echo "Multiple Android devices connected: ${connected[*]}" >&2
            echo "Specify one with --serial <id> or READWISE_ANDROID_SERIAL." >&2
            exit 1
        fi
        device_serial="${connected[0]}"
        adb_cmd+=(-s "$device_serial")
    fi

    echo "Installing $apk_path to Android device $device_serial..."
    "${adb_cmd[@]}" install -r "$apk_path"
    echo "Installed $app_name ($android_package) on $device_serial."
    if [[ "$launch_app" == true ]]; then
        echo "Launching $android_activity on $device_serial..."
        "${adb_cmd[@]}" shell am start -n "$android_activity"
    fi
}

if [[ "$install_only" == true ]]; then
    if [[ "$package_format" != "apk" ]]; then
        echo "--install-only requires --format apk" >&2
        exit 1
    fi
    if [[ -f "$dist_artifact" ]]; then
        install_apk_to_device "$dist_artifact"
    elif [[ -f "$nsh_artifact" ]]; then
        install_apk_to_device "$nsh_artifact"
    else
        echo "No existing APK found at $dist_artifact or $nsh_artifact" >&2
        exit 1
    fi
    exit 0
fi

# Configure Android SDK / NDK environment for `nsh package --target android`.
sdk_dir="$(locate_android_sdk_dir || true)"
if [[ -z "$sdk_dir" ]]; then
    echo "Could not locate an Android SDK with NDK & platforms; set READWISE_ANDROID_SDK_PATH or ANDROID_HOME." >&2
    exit 1
fi
ndk_dir="$(locate_android_ndk_dir "$sdk_dir" || true)"
if [[ -z "$ndk_dir" ]]; then
    echo "Could not locate an Android NDK under $sdk_dir/ndk; set ANDROID_NDK_HOME." >&2
    exit 1
fi

export ANDROID_HOME="$sdk_dir"
export ANDROID_SDK_ROOT="$sdk_dir"
export ANDROID_NDK_HOME="$ndk_dir"
export ANDROID_NDK_ROOT="$ndk_dir"
export PATH="$sdk_dir/platform-tools:$PATH"

# Locate a runnable JDK (verified with `java -version` so non-native x86_64 JVMs on
# Apple Silicon without Rosetta are never selected for apksigner / bundletool).
locate_working_java_home() {
    local candidate
    local -a candidates=()
    if [[ -n "${JAVA_HOME:-}" && "$JAVA_HOME" != *1.8* ]]; then
        candidates+=("$JAVA_HOME")
    fi
    if [[ -n "$sdk_dir" && -d "$sdk_dir/openjdk" ]]; then
        candidates+=("$sdk_dir/openjdk")
    fi
    candidates+=(
        "/opt/homebrew/opt/openjdk"
        "/opt/homebrew/opt/openjdk@21"
        "/opt/homebrew/opt/openjdk@17"
        "/Applications/Android Studio.app/Contents/jbr/Contents/Home"
    )
    local mp_jdk
    for mp_jdk in "$HOME"/.cargo/git/checkouts/makepad-*/*/tools/cargo_makepad/android_33_*/openjdk; do
        [[ -d "$mp_jdk" ]] && candidates+=("$mp_jdk")
    done
    if command -v /usr/libexec/java_home >/dev/null 2>&1; then
        local arch_home=""
        arch_home="$(/usr/libexec/java_home -a "$(uname -m)" -v 17+ 2>/dev/null || true)"
        [[ -n "$arch_home" ]] && candidates+=("$arch_home")
        arch_home="$(/usr/libexec/java_home -a "$(uname -m)" 2>/dev/null || true)"
        [[ -n "$arch_home" ]] && candidates+=("$arch_home")
    fi
    if [[ -n "${JAVA_HOME:-}" ]]; then
        candidates+=("$JAVA_HOME")
    fi
    for candidate in "${candidates[@]}"; do
        if [[ -n "$candidate" && -x "$candidate/bin/java" ]] \
            && "$candidate/bin/java" -version >/dev/null 2>&1; then
            (cd "$candidate" && pwd)
            return 0
        fi
    done
    return 1
}

if working_jdk="$(locate_working_java_home)"; then
    export JAVA_HOME="$working_jdk"
    export PATH="$JAVA_HOME/bin:$PATH"
fi

ensure_rust_targets

# Validate Cargo.lock integrity before invoking the Android cross-build.
cargo metadata --locked --offline --no-deps --format-version 1 >/dev/null

pkg_args=(
    package
    --target android
    --abi "$android_abi"
    --format "$package_format"
    --out "$nsh_out_dir"
)

if [[ -f "$project_dir/resources/icon.png" ]]; then
    pkg_args+=(--icon "$project_dir/resources/icon.png")
fi

if [[ -n "$release_keystore" ]]; then
    if [[ ! -f "$release_keystore" ]]; then
        echo "Release keystore does not exist: $release_keystore" >&2
        exit 1
    fi
    pkg_args+=(--keystore "$release_keystore")
    if [[ -n "$key_alias" ]]; then
        pkg_args+=(--key-alias "$key_alias")
    fi
    if [[ -n "$keystore_password" ]]; then
        pkg_args+=(--keystore-password "$keystore_password")
    fi
fi

if [[ "$verbose" == true ]]; then
    pkg_args+=(--verbose)
fi

echo "Building $app_name ($android_package v$app_version) for Android [$android_abi]..."
echo "  ANDROID_HOME:     $ANDROID_HOME"
echo "  ANDROID_NDK_HOME: $ANDROID_NDK_HOME"
nsh "${pkg_args[@]}"

if [[ ! -s "$nsh_artifact" ]]; then
    echo "Expected Android package was not generated at $nsh_artifact" >&2
    exit 1
fi

mkdir -p "$dist_dir"
install -m 0644 "$nsh_artifact" "$dist_artifact"
test -s "$dist_artifact"

artifact_size="$(du -h "$dist_artifact" | awk '{ print $1 }')"
format_upper="$(printf '%s' "$package_format" | tr '[:lower:]' '[:upper:]')"
echo "Android $format_upper: $dist_artifact ($artifact_size)"
if [[ -z "$release_keystore" ]]; then
    echo "The package uses NSH's debug signature and is intended for device testing."
    echo "Pass --keystore <path> (or set READWISE_ANDROID_KEYSTORE) for release signing."
fi

if [[ "$install_apk" == true ]]; then
    if [[ "$package_format" != "apk" ]]; then
        echo "Skipping adb install: --format $package_format is not directly installable via adb." >&2
        exit 0
    fi
    install_apk_to_device "$dist_artifact"
fi
