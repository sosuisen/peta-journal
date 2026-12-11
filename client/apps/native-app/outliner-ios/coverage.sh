#!/bin/sh
# Runs every test of outliner-ios in the simulator with code coverage: the tests of the packages
# (Tests/), of the app (AppTests/) and of the screen (UITests/). Prints the lines covered of each
# file, and fails when less than 90% of the lines are covered. The lines are counted over the
# whole module, the app (App/) and its packages (Sources/), not file by file.
#
#   ./coverage.sh [step] [--device <name>]
#
# The steps, each after the one before; without one, all three:
#   build   builds the app and the tests once, with the counting of the lines (build-for-testing)
#   shard   runs the tests of one shard (shards.mjs) on what build built (test-without-building).
#           PETA_IOS_SHARD of PETA_IOS_SHARDS; without them, one shard with every test. It
#           starts the app once before, to warm the simulator (#1176)
#   boot    only starts the simulator, and does not wait for it: the CI starts it first
#   report  checks that the shards together ran each test once, merges what they counted, and
#           fails under the floor
# The CI runs each shard in a job of its own (.github/workflows/ci.yml, #1524). A test that fails
# runs once more, in its shard, and passes when it passes then (-retry-tests-on-failure), as on
# Android. The log names each test that passed only the second time. When a test of the screen
# fails, a sample of the threads of the app is taken before the test ends it, into the folder
# hangs/ of the shard (watch_hangs, #1813). Which tests ran and passed is read from the result
# bundle, not from the log, which the app writes into too (#1583).
#
# --device runs in another simulator, as `xcrun simctl list devices` names it. Without it, in
# the simulator "PetaJournal tests", which this script makes (an iPhone 18 Pro), or on a runner of
# the CI in its first iPhone. Only those have the guesses of the keyboard turned off (#1533).
#
# Run generate.sh first. The tests of the screen take about 20 minutes in one shard.
#
# Left out of the measurement, with the consent of the developer (#1088):
# - Sources/PetaDropbox/SdkDropbox.swift and Sources/PetaDropbox/DropboxSdk.swift: they only pass
#   each call on to the SDK of Dropbox. A test of them needs a real account of Dropbox.
# - generated/ and ../swift-shared: generate.sh copies generated/ from the dist/ of the bridge,
#   and the Rust tests check them. They are not in the targets below.
# - The bundles of the tests themselves.
set -eu
# The coverage names each file by its real path, also when a link leads to the folder
here=$(cd "$(dirname "$0")" && pwd -P)
floor=90
measured="App/ Sources/"
excluded="Sources/PetaDropbox/SdkDropbox.swift Sources/PetaDropbox/DropboxSdk.swift"

step=all
case "${1:-}" in boot | build | shard | report)
    step=$1
    shift
    ;;
esac
device=
if [ "${1:-}" = --device ]; then
    device=$2
fi

cd "$here"
# A new checkout, such as on a runner of the CI, has no build/ yet, and the logs go there
mkdir -p build
shards=build/shards

# The simulator of the tests on a Mac that is not a runner of the CI. This script makes it, and
# changes its settings (keyboard_settings): the simulators that the developer uses keep theirs
tests_device="PetaJournal tests"

simulator() {
    if [ -n "$device" ]; then
        :
    elif [ "${GITHUB_ACTIONS:-}" = true ]; then
        # A runner of the CI makes its simulators new for the job: its first iPhone
        device=$(xcrun simctl list devices available | sed -n 's/^ *\(iPhone[^(]*[^ (]\) *(.*/\1/p' | head -n 1)
    else
        device=$tests_device
        if ! xcrun simctl list devices available | grep -qF "    $tests_device ("; then
            # An iPhone 18 Pro, in which the tests ran before, with the newest iOS
            xcrun simctl create "$tests_device" "iPhone 18 Pro" >/dev/null
            echo "Made the simulator \"$tests_device\" for the tests"
        fi
    fi
    echo "Simulator: $device"
}

# The settings of the keyboard that the tests turn off, as "<domain> <key>", each set to NO
# (#1533). They are the guesses of the keyboard; none of the tests reads them:
#   KeyboardAutocorrection     Auto-Correction
#   KeyboardPrediction         Predictive Text, the guesses above the keys
#   KeyboardInlineCompletion   Show Predictions Inline
# Left on, as the tests may see what they do: Auto-Capitalization, Smart Punctuation, Check
# Spelling, Math Results.
# Why: in a run of the CI where a test failed (#1533), each key took 1 to 6 s to go in, the
# keyboard of the system dropped the app (a timeout of the KeyboardArbiter), and the edit ended;
# the app logged CandidateGeneration at work. That the guesses caused it is a guess, not checked.
# If the reruns on main do not fall, take this out: this list, keyboard_settings, keyboard_check
# and their calls in shard and boot.
keyboard_off="com.apple.keyboard.preferences KeyboardAutocorrection
com.apple.keyboard.predictive KeyboardPrediction
com.apple.keyboard.predictive KeyboardInlineCompletion"

# Whether keyboard_off goes to $device: only to the simulator that this script made, and to the
# simulators of a runner of the CI, which are new for each job. Not to a simulator of the developer
keyboard_ours() {
    [ "$device" = "$tests_device" ] || [ "${GITHUB_ACTIONS:-}" = true ]
}

# Writes keyboard_off into the files of the settings of $device, before it starts: the keyboard
# reads them when the simulator starts (whether it reads a change while it runs is not known). A
# simulator that is running and lacks them is shut down first, and started again. The simulator
# of the tests keeps them, and later runs change nothing
keyboard_settings() {
    if ! keyboard_ours; then
        echo "The keyboard of \"$device\" is as its settings say: only \"$tests_device\" has its guesses turned off"
        return
    fi
    # "<id> <state> <folder of the data>" of the simulator of that name with the newest iOS, the
    # one that simctl and xcodebuild take for the name: a runner of the CI has one in each iOS
    found=$(xcrun simctl list devices available -j | node -e '
        const all = JSON.parse(require("fs").readFileSync(0, "utf8")).devices;
        const version = (runtime) => (runtime.match(/iOS-([0-9-]+)$/)?.[1] ?? "0").split("-").map(Number);
        const newer = (a, b) => { for (let i = 0; i < 3; i++) if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0); return false; };
        let best;
        for (const [runtime, devices] of Object.entries(all))
            for (const d of devices)
                if (d.name === process.argv[1] && (!best || newer(version(runtime), best.v))) best = { v: version(runtime), d };
        if (best) console.log(best.d.udid + "\t" + best.d.state + "\t" + best.d.dataPath);
    ' "$device")
    if [ -z "$found" ]; then
        echo "No simulator \"$device\"" >&2
        exit 1
    fi
    udid=$(echo "$found" | cut -f 1)
    state=$(echo "$found" | cut -f 2)
    prefs="$(echo "$found" | cut -f 3)/Library/Preferences"
    missing=no
    while read -r domain key; do
        if [ "$(plutil -extract "$key" raw "$prefs/$domain.plist" 2>/dev/null)" != false ]; then missing=yes; fi
    done <<EOF
$keyboard_off
EOF
    [ "$missing" = yes ] || return 0
    if [ "$state" = Booted ]; then xcrun simctl shutdown "$udid"; fi
    mkdir -p "$prefs"
    while read -r domain key; do
        [ -f "$prefs/$domain.plist" ] || plutil -create binary1 "$prefs/$domain.plist"
        plutil -replace "$key" -bool NO "$prefs/$domain.plist"
    done <<EOF
$keyboard_off
EOF
    if [ "$state" = Booted ]; then xcrun simctl boot "$udid"; fi
    echo "Turned off in \"$device\": $(echo "$keyboard_off" | awk '{ print $2 }' | tr '\n' ' ')"
}

# Fails unless the started simulator reads keyboard_off as off
keyboard_check() {
    keyboard_ours || return 0
    booted=$(xcrun simctl list devices booted | grep -F "    $device (" | sed -n 's/.*(\([0-9A-F-]\{36\}\)).*/\1/p' | head -n 1)
    while read -r domain key; do
        if [ "$(xcrun simctl spawn "$booted" defaults read "$domain" "$key" 2>/dev/null)" != 0 ]; then
            echo "The simulator \"$device\" does not have $key off" >&2
            exit 1
        fi
    done <<EOF
$keyboard_off
EOF
}

# The errors of a log, or its end. A panic of the core names where it stopped on the line after
# "panicked at" (#1176)
failures() {
    awk '/error:|Test Case.*failed|TEST FAILED/ { print; found = 1 } /panicked at/ { print; getline; print; found = 1 }
        END { exit !found }' "$1" || tail -n 30 "$1"
}

build() {
    simulator
    # The project asks for the file, also when the app is built without the sync
    [ -f Dropbox.xcconfig ] || : >Dropbox.xcconfig
    xcodegen generate --quiet
    rm -rf build/Build/Products
    # A Mac that goes to sleep stops the build
    if ! caffeinate -dimsu xcodebuild -project PetaJournal.xcodeproj -scheme PetaJournal \
        -destination "platform=iOS Simulator,name=$device" -derivedDataPath build \
        -enableCodeCoverage YES build-for-testing >build/build.log 2>&1; then
        failures build/build.log
        echo "The build failed. The whole log is in $here/build/build.log" >&2
        exit 1
    fi
    # The tests, from the symbols of the bundles: the shards split them without a simulator
    find build/Build/Products -name '*.xctest' -type d | while read -r bundle; do
        find "$bundle" -maxdepth 1 -type f -exec nm -U -j {} \; 2>/dev/null
    done | xcrun swift-demangle >build/symbols.txt
    node shards.mjs list build/symbols.txt build/Build/Products/tests.txt
    echo "$(wc -l <build/Build/Products/tests.txt | tr -d ' ') tests"
}

# Starts the app once in the simulator, with a journal of its own, and ends it when the core has
# made the journal. On a new simulator, the first test of a run waited longer than its limit for
# what a first start costs: the sync of DownloadWhileEditingTests (#1176, #1553). The tests and
# their limits stay as they are
warm() {
    journal=$(mktemp -d)
    xcrun simctl install "$device" build/Build/Products/Debug-iphonesimulator/PetaJournal.app
    SIMCTL_CHILD_PETA_ROOT="$journal" xcrun simctl launch "$device" com.sosuisha.petajournal >/dev/null
    waited=0
    while [ ! -d "$journal/data" ] && [ "$waited" -lt 60 ]; do
        sleep 1
        waited=$((waited + 1))
    done
    xcrun simctl terminate "$device" com.sosuisha.petajournal
    rm -rf "$journal"
    echo "Warmed the simulator with the app in $waited s"
}

# Writes how busy the simulator is to the file $1, a line about every 2 s: the seconds since it
# started, the CPU of the processes of the simulators (the children of launchd_sim, in % of one
# core, as ps counts it), and the idle CPU of the Mac in %. It waits for nothing and changes
# nothing. A new simulator runs jobs of its own after it starts, as widgets and wallpapers, and on
# an 8 GB Mac they took the whole machine while the first tests ran (#1584). The lines tell
# whether the runners show that too, before any wait is decided
watch_busy() {
    start=$(date +%s)
    while :; do
        sims=$(ps -Ao pid=,comm= | awk '$2 ~ /launchd_sim$/ { print $1 }' | tr '\n' ' ')
        cpu=$(ps -Ao ppid=,pcpu= | awk -v sims=" $sims" 'index(sims, " " $1 " ") { s += $2 } END { printf "%d", s }')
        # The second line of iostat is the last second; the first counts from the start of the Mac
        idle=$(iostat -C -w 1 -c 2 | tail -n 1 | awk '{ print $(NF - 3) }')
        echo "$(($(date +%s) - start)) $cpu $idle" >>"$1"
        sleep 1
    done
}

# Says, from the lines of watch_busy in $1, how busy the simulator was when the tests began, and
# when its processes first used less than half a core. The first test of the shard and its time
# are in the log $2
busy() {
    awk 'NR == 1 { printf "After warm, the processes of the simulator used %d%% CPU, and the Mac was %d%% idle\n", $2, $3 }
        !found && $2 < 50 { found = 1; at = $1 }
        { last = $1 }
        END {
            if (found) printf "They used less than 50%% CPU %d s after warm\n", at
            else printf "They used 50%% CPU or more for all the %d s watched\n", last
        }' "$1"
    grep -m 1 -E "Test Case .*(passed|failed) \(" "$2" | sed 's/^/The first test of the shard: /' || :
}

# Takes a sample of the threads of the app when a test of the screen asks for it, while the app
# is still as the failure found it (UITests/Hangs.swift, #1813). A test that fails writes
# <name>.request into the folder $1, and waits for <name>.done before its tear-down ends the app.
# The sample goes to <name>.sample.txt beside them, and the CI keeps it with the shard. Only the
# app in the simulator of the UDID $2: another simulator of the Mac may run the app too. It does
# nothing while no test fails
watch_hangs() {
    while :; do
        for request in "$1"/*.request; do
            [ -f "$request" ] || continue
            name=${request%.request}
            if [ -f "$name.done" ]; then continue; fi
            pid=$(pgrep -f "/Devices/$2/.*/PetaJournal\.app/PetaJournal$" | head -n 1)
            if [ -z "$pid" ]; then
                echo "No process of the app in the simulator $2" >"$name.sample.txt"
            elif ! sample "$pid" 3 -file "$name.sample.txt" >"$name.sample.log" 2>&1; then
                cat "$name.sample.log" >>"$name.sample.txt"
            fi
            rm -f "$name.sample.log"
            : >"$name.done"
        done
        sleep 1
    done
}

shard() {
    simulator
    keyboard_settings
    # The simulator starts while the rest gets ready: it takes minutes on a new runner
    xcrun simctl boot "$device" 2>/dev/null || :
    index=${PETA_IOS_SHARD:-0}
    count=${PETA_IOS_SHARDS:-1}
    # A shard of an earlier run would be taken for this one, when this machine runs them all
    [ "$count" = 1 ] && rm -rf "$shards"
    dir=$shards/shard-$index
    rm -rf "$dir"
    mkdir -p "$dir"
    xctestrun=$(ls build/Build/Products/*.xctestrun 2>/dev/null | head -n 1)
    if [ -z "$xctestrun" ]; then
        echo "The tests are not built: run ./coverage.sh build" >&2
        exit 1
    fi
    if [ ! -f build/Build/Products/tests.txt ]; then
        echo "The tests are not listed: run ./coverage.sh build" >&2
        exit 1
    fi
    args=$(node shards.mjs plan build/Build/Products/tests.txt "$index" "$count" "$dir")
    # Without an argument, xcodebuild would run every test: only one shard in all does
    if [ -z "$args" ] && [ "$count" != 1 ]; then
        node shards.mjs result "$dir" /dev/null
        return
    fi
    # One argument for each line. No name of a test has a space
    set --
    for arg in $args; do set -- "$@" "$arg"; done
    xcrun simctl bootstatus "$device" >/dev/null
    keyboard_check
    warm
    watch_busy "$dir/busy.log" &
    watcher=$!
    hangs=$here/$dir/hangs
    udid=$(xcrun simctl list devices booted | grep -F "    $device (" | sed -n 's/.*(\([0-9A-F-]\{36\}\)).*/\1/p' | head -n 1)
    watch_hangs "$hangs" "$udid" &
    sampler=$!
    # A Mac that goes to sleep stops the simulator, and the tests then wait in vain
    tested=0
    # The runner of the tests gets PETA_HANGS from TEST_RUNNER_PETA_HANGS
    TEST_RUNNER_PETA_HANGS=$hangs caffeinate -dimsu xcodebuild test-without-building -xctestrun "$xctestrun" \
        -destination "platform=iOS Simulator,name=$device" -enableCodeCoverage YES \
        -resultBundlePath "$dir/coverage.xcresult" -retry-tests-on-failure -test-iterations 2 \
        "$@" >"$dir/coverage.log" 2>&1 || tested=$?
    kill "$watcher" "$sampler" 2>/dev/null || :
    for taken in "$hangs"/*.sample.txt; do
        if [ -f "$taken" ]; then echo "A sample of the app, taken when a test failed: $taken"; fi
    done
    busy "$dir/busy.log" "$dir/coverage.log"
    if [ "$tested" != 0 ]; then
        failures "$dir/coverage.log"
        results "$dir" && node shards.mjs result "$dir" "$dir/tests.json" || true
        echo "The tests failed. The whole log is in $here/$dir/coverage.log" >&2
        exit 1
    fi
    grep -E "Executed [0-9]+ tests" "$dir/coverage.log" | tail -n 1
    results "$dir"
    node shards.mjs result "$dir" "$dir/tests.json"
}

# The tests of the shard and their outcomes, from the result bundle. Not from the log: the app
# writes into it too, and once split the line of the result of a test (#1583)
results() {
    xcrun xcresulttool get test-results tests --path "$1/coverage.xcresult" >"$1/tests.json"
}

report() {
    node shards.mjs check "$shards"
    rm -rf build/coverage.xcresult
    set --
    for result in "$shards"/shard-*/coverage.xcresult; do
        [ -d "$result" ] && set -- "$@" "$result"
    done
    if [ $# = 1 ]; then
        cp -R "$1" build/coverage.xcresult
    else
        xcrun xcresulttool merge "$@" --output-path build/coverage.xcresult
    fi
    measure
}

measure() {
    # One line for each file of the folders measured: "<path> <covered> <lines>". The archive holds
    # each file once, with the counts of every binary that runs it: the app, and the bundles of the
    # tests that link the packages. The report by target is not used: it left the packages out of one
    # run
    files=$(xcrun xccov view --archive --file-list build/coverage.xcresult | while read -r file; do
        path=${file#"$here"/}
        for folder in $measured; do
            # The pattern opens with "(": without it, the shell takes ")" for the end of "$("
            case "$path" in ("$folder"*)
                # A line is "<number>: <count>", or "<number>: *" when nothing runs there
                xcrun xccov view --archive --file "$file" build/coverage.xcresult | awk -v path="$path" -F: '
                    $1 ~ /^ *[0-9]+$/ { gsub(/ /, "", $2); if ($2 != "*") { lines++; if ($2 + 0 > 0) covered++ } }
                    END { print path, covered + 0, lines + 0 }'
                ;;
            esac
        done
    done)
    if [ -z "$files" ]; then
        echo "No file in the report." >&2
        exit 1
    fi

    echo "$files" | awk -v excluded="$excluded" -v floor="$floor" '
        BEGIN { split(excluded, left, " "); for (i in left) out[left[i]] = 1 }
        {
            path = $1
            if (path in out) { printf "%-45s left out\n", path; found[path] = 1; next }
            printf "%-45s %5d of %5d\n", path, $2, $3
            covered += $2
            lines += $3
        }
        END {
            # A file that was renamed would be measured again, and the list would not tell
            for (path in out) if (!(path in found)) { print "Not in the report: " path > "/dev/stderr"; exit 1 }
            printf "Lines covered: %d of %d (%.2f%%), the floor is %d%%\n", covered, lines, covered * 100 / lines, floor
            if (covered * 100 < floor * lines) {
                print "The coverage is under the floor." > "/dev/stderr"
                exit 1
            }
        }
    '
}

case $step in
boot)
    simulator
    keyboard_settings
    xcrun simctl boot "$device" 2>/dev/null || :
    ;;
build) build ;;
shard) shard ;;
report) report ;;
all)
    build
    shard
    report
    ;;
esac
