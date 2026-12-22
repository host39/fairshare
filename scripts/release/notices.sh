#!/bin/sh
# Writes the licence texts of the Rust standard library and of every crate linked into the server,
# the MCP program and the apps. Their licences ask for these notices to travel with the binaries, so the
# release archives and the container image include the file.
#
# Usage, from the repository root (TARGET picks another platform than this one):
#   scripts/release/notices.sh dist/THIRD_PARTY_NOTICES.txt
set -eu

out=${1:?usage: scripts/release/notices.sh OUTPUT}
target=${TARGET:-$(rustc -vV | sed -n 's/^host: //p')}
home=${CARGO_HOME:-$HOME/.cargo}
line="================================================================"

title() {
	printf '%s\n%s\n%s\n\n' "$line" "$1" "$line"
}

# Prints every licence, notice and copyright file at the top of a folder. Fails without one.
texts() {
	files=$(find "$1" -maxdepth 1 -type f \( -iname 'licen[cs]e*' -o -iname 'copying*' \
		-o -iname 'copyright*' -o -iname 'notice*' -o -iname 'unlicense*' \) ! -iname '*.html' | sort)
	[ -n "$files" ] || return 1
	printf '%s\n' "$files" | while read -r file; do
		printf -- '--- %s ---\n\n' "$(basename "$file")"
		cat "$file"
		printf '\n\n'
	done
}

# One line per crate: name, version, licence, repository.
crates=$(cargo tree --locked --target "$target" -e normal --prefix none \
	-p fairshare-api -p fairshare-mcp-stdio -p fairshare-vault -f '{p}|{l}|{r}' |
	sed -e 's/ (\*)$//' -e 's/ (proc-macro)//' | grep -v -e '(/' -e '^$' | sort -u)

{
	printf 'Fairshare includes the Rust standard library and the crates below.\n'
	printf 'Each is distributed under its own licence.\n\n'
	title "Rust standard library, $(rustc --version)"
	printf 'Licence: MIT OR Apache-2.0\nhttps://github.com/rust-lang/rust\n\n'
	for name in MIT Apache-2.0; do
		cat "$(rustc --print sysroot)/share/doc/rust/licenses/$name.txt"
		printf '\n\n'
	done
	printf '%s\n' "$crates" | while IFS='|' read -r crate licence repository; do
		name=${crate%% *}
		version=${crate#* v}
		version=${version%% *}
		title "$name $version"
		printf 'Licence: %s\n%s\n\n' "$licence" "$repository"
		case $crate in
		*"(http"*)
			# A crate from a Git repository carries the repository's licence.
			commit=${crate##*#}
			dir=$(find "$home/git/checkouts" -mindepth 2 -maxdepth 2 -type d \
				-name "$(printf '%.7s' "${commit%)}")" | head -n 1)
			;;
		*) dir=$(find "$home/registry/src" -mindepth 2 -maxdepth 2 -type d -name "$name-$version" | head -n 1) ;;
		esac
		[ -n "$dir" ] || {
			echo "notices: the source of $name $version is not here; run cargo fetch" >&2
			exit 1
		}
		texts "$dir" || printf 'The package contains no licence file.\n\n'
	done
} >"$out"
