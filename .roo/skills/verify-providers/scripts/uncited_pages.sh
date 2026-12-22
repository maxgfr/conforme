#!/bin/bash
# List the pages of each vendor's docs index (llms.txt or sitemap.xml) that are
# on a topic conforme cares about and that no docs/providers file cites yet.
#
# Usage: uncited_pages.sh <project_root> <output_dir>
# Writes <output_dir>/<site>.all (every page) and <site>.new (candidates), and
# prints the counts. Candidates are leads: open each before citing it. Exits 1
# when an index was not read: what that vendor added is unknown, not nothing.
set -u
root=${1:?project root}
out=${2:?output directory}
mkdir -p "$out"

# One spelling per page: an llms.txt lists `<page>.md`, often with an `#anchor`,
# where the provider docs cite `<page>`.
normalize() { sed -E 's/[#?].*$//; s/[.,]$//; s/\.md$//; s:/$::' | sort -u; }

grep -oh 'https://[^ )>,`"]*' "$root"/docs/providers/*.md | normalize > "$out/cited.txt"

topics='rule|skill|agent|mcp|config|setting|instruction|memory|steering|context|custom|mode|hook|command|prompt|trust|permission|plugin|extension|cli'
skip='/(zh|ja|ko|fr|de|es|pt|ru|it|tr|id|pl|vi|uk|zh-cn|zh-tw|pt-br)(/|$)|blog|pricing'

failed=0
# One docs index per vendor; add a line when an adapter is added. An optional
# third field keeps only the pages under that URL prefix (a site-wide sitemap).
while read -r site url prefix; do
  curl -sS -A 'Mozilla/5.0' --max-time 60 -L "$url" 2>/dev/null \
    | grep -oE 'https://[^ <>"()]*' | grep -F "${prefix:-https://}" | normalize > "$out/$site.all"
  if [ ! -s "$out/$site.all" ]; then
    printf '%-10s not read: %s (find its current docs index)\n' "$site" "$url"
    failed=1
    continue
  fi
  grep -iE "$topics" "$out/$site.all" | grep -viE "$skip" | grep -vxFf "$out/cited.txt" > "$out/$site.new"
  printf '%-10s %5s pages, %4s uncited on topic\n' "$site" "$(wc -l < "$out/$site.all")" "$(wc -l < "$out/$site.new")"
done <<'SITES'
claude https://code.claude.com/docs/llms.txt
grok https://docs.grok.com/llms.txt https://docs.grok.com/build/
codex https://developers.openai.com/codex/llms.txt
opencode https://opencode.ai/sitemap.xml
kilo https://kilo.ai/docs/llms.txt
gemini https://geminicli.com/llms.txt
copilot https://docs.github.com/llms.txt
vscode https://code.visualstudio.com/sitemap.xml
zed https://zed.dev/docs/llms.txt
kiro https://kiro.dev/llms.txt
devin https://docs.devin.ai/llms.txt
zoocode https://docs.zoocode.dev/sitemap.xml
vibe https://docs.mistral.ai/sitemap.xml https://docs.mistral.ai/vibe/
antigravity https://antigravity.google/docs/llms.txt
SITES
echo "DeepSeek Harness has no docs index: browse its developer docs and the repository's docs/ tree."
exit $failed
