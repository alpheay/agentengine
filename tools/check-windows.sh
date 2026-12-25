#!/bin/sh
# Type check everything for Windows on a Mac or on Linux: `sh tools/check-windows.sh`, with options for clippy at its end.
#
# Rust needs nothing for that but the standard library of the target. A few packages compile C, which would need the
# headers of Windows. A type check never links their result, so this script stands in for the compiler of C and for its
# archiver, and writes empty files. A mistake in C, and everything that happens when a game runs, shows only on
# Windows: docs/Windows.md.
set -e
target=x86_64-pc-windows-msvc
if [ -n "$AGENTENGINE_NO_C" ]; then
	# A build script calls it as `cl -o FILE ..`, `cl -FoFILE ..`, `lib -out:FILE ..` or `ar cq FILE ..`.
	next=
	for word; do
		[ -n "$next" ] && : >"$word" && exit
		case $word in
		-o) next=1 ;;
		-Fo* | /Fo*) : >"${word#?Fo}" && exit ;;
		-out:* | /out:* | -OUT:* | /OUT:*) : >"${word#?????}" && exit ;;
		*.a | *.lib) : >"$word" && exit ;;
		esac
	done
	exit
fi
cd "$(dirname "$0")/.."
rustup target list --installed | grep -q $target || rustup target add $target
me=$PWD/tools/check-windows.sh
chmod +x "$me"
for tool in CC CXX AR RANLIB; do
	export "${tool}_x86_64_pc_windows_msvc=$me"
done
# In a folder of its own, because an empty library must never reach a build that links.
AGENTENGINE_NO_C=1 RUSTC_WRAPPER= exec cargo clippy --workspace --all-targets --target $target \
	--target-dir target/windows "$@" -- -D warnings
