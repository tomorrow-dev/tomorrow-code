#!/usr/bin/env bash
# Totaux de docs/internal/parity.md, calculés sur les lignes des tables (hors section « Hors périmètre »).
# Une ligne à plusieurs sources compte pour chacune dans les totaux par source.
# La section « TUI → web » (trois colonnes) a son statut en tête de la dernière colonne (`fait : …`).
awk -F'|' '
/^## Hors périmètre/ { out = 1 } /^## / && !/^## Hors périmètre/ { out = 0 }
/^##+ / { sec = $0; sub(/^#+ /, "", sec) }
/^\|/ && !out && (NF >= 6 || (NF == 5 && sec == "TUI → web")) {
  if (NF == 5) { st = $4; sub(/ *:.*/, "", st); tr = ""; src = "" }
  else { st = $(NF-1); tr = $(NF-2); src = $3 }
  gsub(/^ +| +$/, "", st); gsub(/^ +| +$/, "", tr)
  if (st == "Statut" || st ~ /^-+$/ || st ~ /^Web/) next
  status[st]++; bysec[sec, st]++; if (!(sec in seen)) { seen[sec] = 1; order[++n] = sec }
  if (st == "à faire" && tr != "") todo[tr]++
  if (st != "hors périmètre") { if (src ~ /CC/) cc++; if (src ~ /Codex/) cx++; if (src ~ /Fork/) fk++ }
}
END {
  printf "CC %d, Codex %d, Fork %d (lignes comptées par source)\n", cc, cx, fk
  printf "À faire par tranche :"; for (t = 1; t <= 7; t++) printf " T%d %d", t, todo[t]; print ""
  for (s in status) printf "%s : %d\n", s, status[s]
  print "Par section :"
  for (i = 1; i <= n; i++) {
    line = ""
    for (s in status) if (bysec[order[i], s]) line = line sprintf("%s%s %d", line == "" ? "" : ", ", s, bysec[order[i], s])
    printf "  %s : %s\n", order[i], line
  }
}' "$(dirname "$0")/parity.md"
