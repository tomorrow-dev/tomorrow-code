# Génère les maquettes statiques (une barre latérale commune). python3 build.py
RAIL = """<aside class="rail">
  <div class="top"><span class="proj"><span class="pdot p1"></span>Tous les projets</span><span class="bell"><i data-i="bell"></i><i></i></span></div>
  <a class="nav"><i data-i="search"></i>Rechercher<span class="kbd">Ctrl K</span></a>
  <a class="nav"><i data-i="plus"></i>Nouvelle session<span class="kbd">C</span></a>
  <div style="height:12px"></div>
  <a class="nav {home}"><i data-i="home"></i>Accueil<span class="n you">2</span></a>
  <a class="nav {work}"><i data-i="work"></i>Travail</a>
  <a class="nav {sessions}"><i data-i="sessions"></i>Sessions<span class="n">3 en cours</span></a>
  <div class="group"><i data-i="more"></i>Plus</div>
  <div class="group" style="margin-top:4px">Projets</div>
  <a class="nav"><span class="pdot p1"></span>tomorrow-code</a>
  <a class="nav"><span class="pdot p2"></span>sycode-v1</a>
  <a class="nav"><span class="pdot p3"></span>lowpoly-engine</a>
  <div class="grow"></div>
  <a class="nav"><i data-i="settings"></i>Réglages</a>
</aside>"""

def page(name, title, active, main):
    rail = RAIL.format(home="on" if active == "home" else "", work="on" if active == "work" else "", sessions="on" if active == "sessions" else "")
    html = f"""<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>{title}</title>
<link rel="stylesheet" href="mock.css"></head><body><div class="app">{rail}<main class="main">{main}</main></div>
<script src="icons.js"></script></body></html>"""
    open(name, "w").write(html)

# Accueil
HOME = """
<div style="flex:1;overflow:auto">
<div style="max-width:var(--read);margin:0 auto;padding:var(--s7) 0 var(--s6);display:flex;flex-direction:column;gap:var(--s6)">
  <div>
    <h1 style="margin:0 0 var(--s4);font-size:var(--t24);line-height:32px;font-weight:600;color:var(--strong)">Bonjour Sam. Qu'est-ce qu'on fait ?</h1>
    <div class="box" style="padding:var(--s3) var(--s4);box-shadow:var(--shadow-pop)">
      <div style="min-height:48px;color:var(--faint)">Décris une tâche, pose une question, colle une erreur…</div>
      <div style="display:flex;align-items:center;gap:var(--s2)">
        <span class="chip"><span class="pdot p1"></span>tomorrow-code</span>
        <span class="chip">Opus 5.5</span>
        <span style="flex:1"></span>
        <span class="meta">Entrée pour lancer</span>
        <span class="btn primary sm"><i data-i="send"></i></span>
      </div>
    </div>
  </div>

  <section>
    <div class="h3" style="display:flex;justify-content:space-between"><span>À toi · 2</span><span class="faint">sinon appliqué seul dans 15 min</span></div>
    <div class="box" style="padding:0">
      <div class="row" style="padding:0 var(--s4)"><span class="st you"></span><span class="title">Fusionner « Borne du contexte par session » ?</span><span class="proj"><span class="pdot p1"></span>tomorrow-code</span><span class="meta">il y a 12 min</span><span class="btn sm">Fusionner</span></div>
      <div class="row" style="padding:0 var(--s4);border-bottom:0"><span class="st you"></span><span class="title">Quel connecteur en premier ? <span class="muted">Recommandé : GitHub</span></span><span class="proj"><span class="pdot p2"></span>sycode-v1</span><span class="meta">dans 9 min</span><span class="btn sm">GitHub</span></div>
    </div>
  </section>

  <section>
    <div class="h3">En cours · 3</div>
    <div class="box" style="padding:0">
      <div class="row" style="padding:0 var(--s4)"><span class="st live"></span><span class="title">Corrige le parseur SSE Gemini <span class="muted">· lance les tests du provider</span></span><span class="proj"><span class="pdot p1"></span>tomorrow-code</span><span class="meta">42 min</span></div>
      <div class="row" style="padding:0 var(--s4)"><span class="st live"></span><span class="title">CLAUDE.md dans le préfixe de cache <span class="muted">· modifie context/prefix.rs</span></span><span class="proj"><span class="pdot p1"></span>tomorrow-code</span><span class="meta">18 min</span></div>
      <div class="row" style="padding:0 var(--s4);border-bottom:0"><span class="st live"></span><span class="title">Shader de l'eau <span class="muted">· attend la fin de cargo build</span></span><span class="proj"><span class="pdot p3"></span>lowpoly-engine</span><span class="meta">6 min</span></div>
    </div>
  </section>

  <section>
    <div class="h3" style="display:flex;justify-content:space-between"><span>Sessions récentes</span><a class="muted" style="text-decoration:none">Tout voir</a></div>
    <div class="box" style="padding:0">
      <div class="row" style="padding:0 var(--s4)"><span class="st done"></span><span class="title">Pagination de /api/backlog</span><span class="proj"><span class="pdot p1"></span>tomorrow-code</span><span class="meta">hier 18:04</span></div>
      <div class="row" style="padding:0 var(--s4)"><span class="st done"></span><span class="title">Migration des routes en anglais</span><span class="proj"><span class="pdot p1"></span>tomorrow-code</span><span class="meta">hier 15:31</span></div>
      <div class="row" style="padding:0 var(--s4)"><span class="st"></span><span class="title">Pourquoi le quota baisse si vite ?</span><span class="proj"><span class="pdot p2"></span>sycode-v1</span><span class="meta">9 déc.</span></div>
      <div class="row" style="padding:0 var(--s4)"><span class="st done"></span><span class="title">Ombres portées du terrain</span><span class="proj"><span class="pdot p3"></span>lowpoly-engine</span><span class="meta">8 déc.</span></div>
      <div class="row" style="padding:0 var(--s4);border-bottom:0"><span class="st done"></span><span class="title">Relecture du README</span><span class="proj"><span class="pdot p1"></span>tomorrow-code</span><span class="meta">8 déc.</span></div>
    </div>
  </section>
  <p class="meta" style="margin:0">Cette semaine : 14 livrés · jalon « Remplacer Claude Code » à 71 % · <a class="muted">Voir dans Travail</a></p>
</div></div>"""
page("home.html", "Accueil", "home", HOME)

# Travail + panneau
def card(title, proj, meta, badge="", st="", hover=False, sel=False):
    b = f'<span class="badge {badge[0]}">{badge[1]}</span>' if badge else ""
    style = "outline:2px solid var(--strong);outline-offset:-1px;" if sel else ""
    return f"""<div style="{style}background:var(--surface);border:1px solid var(--border);border-radius:var(--r-lg);padding:var(--s2) var(--s3);display:flex;flex-direction:column;gap:6px">
<div style="display:flex;gap:var(--s2);align-items:flex-start"><span class="st {st}" style="margin-top:3px"></span><span style="flex:1;color:var(--strong);font-size:var(--t13);line-height:20px">{title}</span></div>
<div style="display:flex;align-items:center;gap:var(--s2);padding-left:22px"><span class="pdot {proj[0]}"></span><span class="meta">{proj[1]}</span>{b}<span class="meta" style="margin-left:auto">{meta}</span></div></div>"""
P1 = ("p1", "tomorrow-code"); P2 = ("p2", "sycode-v1"); P3 = ("p3", "lowpoly-engine")
def col(name, n, cards, more):
    return f"""<div style="flex:1;min-width:0;display:flex;flex-direction:column;border-right:1px solid var(--border)">
<div style="flex:none;height:40px;display:flex;align-items:center;gap:var(--s2);padding:0 var(--s4)"><b style="font-size:var(--t13)">{name}</b><span class="meta">{n}</span><span style="flex:1"></span><i data-i="plus"></i></div>
<div style="flex:1;overflow:hidden;padding:0 var(--s3) var(--s3);display:flex;flex-direction:column;gap:var(--s2)">{''.join(cards)}<div class="meta" style="text-align:center;padding:var(--s2)">{more}</div></div></div>"""
WORK = """
<div class="ph"><h1>Travail</h1><span class="count">212</span><div class="acts"><span class="btn primary"><i data-i="plus"></i>Nouvel élément</span></div></div>
<div class="tb"><span class="filter"><i data-i="search"></i>Filtrer…</span><span class="chip">projet : tomorrow-code <i data-i="x"></i></span><span style="flex:1"></span><span class="seg"><span>Liste</span><span class="on">Tableau</span><span>Frise</span></span><span class="btn ghost sm">Récents d'abord</span></div>
<div style="flex:none;display:flex;align-items:center;gap:var(--s3);height:40px;padding:0 var(--s5);border-bottom:1px solid var(--border);background:var(--warn-bg)"><span class="st you"></span><b style="font-size:var(--t13)">2 décisions t'attendent</b><span class="meta">sinon la recommandation s'applique dans 9 min</span><span class="btn sm" style="margin-left:auto">Voir</span></div>
<div style="flex:1;display:flex;min-height:0">""" + col("À faire", 64, [
    card("Pagination par colonne de /api/backlog", P1, "il y a 2 h"),
    card("Routes en anglais et redirections", P1, "il y a 3 h"),
    card("Gabarit des listes : ui/Panel sur dialog", P1, "hier"),
    card("Connecteur Linear", P2, "hier"),
    card("LOD des falaises", P3, "9 déc."),
    card("Toast unique et cloche", P1, "9 déc."),
], "30 sur 64 · la suite se charge en défilant") + col("En cours", 7, [
    card("Corrige le parseur SSE Gemini", P1, "42 min", st="doing", sel=True),
    card("CLAUDE.md dans le préfixe de cache", P1, "18 min", ("review", "À relire"), "doing"),
    card("Hooks PreToolUse délégués à Codex", P1, "1 h 17", ("block", "Bloqué"), "doing"),
    card("Shader de l'eau", P3, "6 min", st="doing"),
], "") + col("Fini", 141, [
    card("Borne du contexte par session", P1, "il y a 20 min", st="done"),
    card("Délai des questions à 15 min", P1, "il y a 1 h", st="done"),
    card("En cours : Arrêter sur la ligne", P1, "il y a 1 h", st="done"),
    card("Ombres portées du terrain", P3, "8 déc.", st="done"),
], "30 sur 141") + """
<div style="width:var(--panel);flex:none"></div></div>
<dialog open class="panel" style="margin:0;padding:0;border:0;border-left:1px solid var(--border);color:inherit;height:auto;max-height:none;inset:0 0 0 auto">
  <div class="grip"></div>
  <header><span class="st doing"></span><span class="id">tc-4f2a</span><span class="sp"></span><span class="iconbtn"><i data-i="expand"></i></span><span class="iconbtn"><i data-i="x"></i></span></header>
  <div class="body">
    <h2>Corrige le parseur SSE Gemini</h2>
    <dl class="props">
      <dt>État</dt><dd><span class="st doing"></span>En cours · 42 min</dd>
      <dt>Projet</dt><dd><span class="pdot p1"></span>tomorrow-code</dd>
      <dt>Jalon</dt><dd>Remplacer Claude Code · 18 déc.</dd>
      <dt>Agent</dt><dd><span class="st live"></span>lance les tests du provider</dd>
      <dt>Branche</dt><dd class="mono"><i data-i="branch"></i>item/tc-4f2a</dd>
    </dl>
    <p style="margin:0;font-size:var(--t14);line-height:22px">Les blocs <code class="mono">data:</code> coupés entre deux trames font échouer la lecture du flux. Garder le reste de la ligne jusqu'à la trame suivante.</p>
    <div><div class="h3">Critères · 2 sur 3 prouvés</div>
      <div class="check"><i data-i="check"></i>Un bloc coupé en deux trames est relu en entier</div>
      <div class="check"><i data-i="check"></i>Tests du provider verts</div>
      <div class="check todo"><i data-i="circle"></i>Aucun écart sur le corpus de 200 flux</div></div>
    <div><div class="h3">Exécution</div><div class="box">
      <div class="step"><i data-i="check" style="color:var(--ok)"></i>Cadrage<span class="d meta">2 min</span></div>
      <div class="step"><i data-i="check" style="color:var(--ok)"></i>Modification de provider/gemini/sse.rs <span class="meta">+42 −12</span><span class="d meta">14 min</span></div>
      <div class="step"><span class="st live"></span>Tests du provider<span class="d meta">en cours</span></div>
      <div class="step"><i data-i="circle"></i><span class="muted">Relecture puis fusion</span></div></div></div>
  </div>
</dialog>"""
page("work.html", "Travail", "work", WORK)

# Session
SESSION = """
<div class="ph"><span class="st live"></span><h1>Corrige le parseur SSE Gemini</h1><span class="meta">tomorrow-code · item/tc-4f2a</span><div class="acts"><span class="btn ghost sm">3 fichiers +42 −12</span><span class="btn sm"><i data-i="stop"></i>Arrêter</span></div></div>
<div style="flex:1;overflow:auto"><div style="max-width:var(--read);margin:0 auto;padding:var(--s6) 0;display:flex;flex-direction:column;gap:var(--s5);font-size:var(--t14);line-height:22px">
  <div style="align-self:flex-end;max-width:85%;background:var(--surface-2);border-radius:var(--r-lg);padding:var(--s2) var(--s3);color:var(--strong)">Le parseur SSE de Gemini casse quand un bloc data: est coupé entre deux trames. Corrige et ajoute un test.</div>
  <p style="margin:0">Je regarde d'abord comment le flux est découpé, puis j'écris un test qui reproduit la coupure.</p>
  <div class="meta" style="display:flex;align-items:center;gap:var(--s2);font-size:var(--t13)"><i data-i="tool"></i>Lu 4 fichiers, cherché « data: » dans 2 dossiers<span class="faint">· 3 s</span></div>
  <p style="margin:0">La cause : <code class="mono">split_frames</code> jette la fin d'une ligne sans retour à la ligne. Je la garde en tampon jusqu'à la trame suivante.</p>
  <div class="box" style="padding:0">
    <div style="display:flex;align-items:center;gap:var(--s2);height:36px;padding:0 var(--s3);border-bottom:1px solid var(--border)"><i data-i="file"></i><span class="mono" style="color:var(--strong)">crates/tmrw-provider/src/gemini/sse.rs</span><span class="meta" style="margin-left:auto"><span style="color:var(--ok)">+18</span> <span style="color:var(--bad)">−6</span></span><span class="btn ghost sm">Voir le diff</span></div>
    <div class="meta" style="padding:var(--s2) var(--s3)">2 autres fichiers modifiés · tests/sse.rs, CHANGELOG.md</div>
  </div>
  <div class="meta" style="display:flex;align-items:center;gap:var(--s2);font-size:var(--t13)"><span class="st live"></span>cargo test -p tmrw-provider sse<span class="faint">· 38 s</span></div>
</div></div>
<div style="flex:none;padding:0 0 var(--s5)"><div class="box" style="max-width:var(--read);margin:0 auto;padding:var(--s3) var(--s4)">
  <div style="min-height:24px;color:var(--faint)">Réponds, ou ajoute une consigne pour la suite…</div>
  <div style="display:flex;align-items:center;gap:var(--s2);margin-top:var(--s2)"><span class="chip">Opus 5.5</span><span class="chip">Édite seul</span><span style="flex:1"></span><span class="meta">Entrée : mettre en file</span><span class="btn primary sm"><i data-i="send"></i></span></div>
</div></div>
<div class="toast">Réponse envoyée<span class="btn sm"><i data-i="undo"></i>Annuler</span></div>"""
page("session.html", "Session", "sessions", SESSION)

# Planche du design system
def sw(var, label):
    return f'<div style="display:flex;flex-direction:column;gap:4px"><div style="height:40px;border-radius:var(--r);background:var({var});border:1px solid var(--border)"></div><span class="meta">{label}</span></div>'
DS = """
<div class="ph"><h1>Design system</h1><span class="count">jetons 2026-12-11</span></div>
<div style="flex:1;overflow:auto;padding:var(--s5);display:grid;grid-template-columns:1fr 1fr;gap:var(--s6);align-content:start">
<section><div class="h3">Typographie · 6 tailles, interlignes sur 4 px</div>
  <div style="font-size:24px;line-height:32px;font-weight:600;color:var(--strong)">24 · Titre d'accueil</div>
  <div style="font-size:20px;line-height:28px;font-weight:600;color:var(--strong)">20 · Titre de panneau</div>
  <div style="font-size:16px;line-height:24px;font-weight:600;color:var(--strong)">16 · Titre de page</div>
  <div style="font-size:14px;line-height:20px">14 · Corps, lignes, fil de session</div>
  <div style="font-size:13px;line-height:20px">13 · Contrôles, navigation, cartes</div>
  <div style="font-size:12px;line-height:16px" class="muted">12 · Méta, dates, compteurs, en-têtes de section</div>
</section>
<section><div class="h3">Couleur · seuls les états portent la couleur</div>
  <div style="display:grid;grid-template-columns:repeat(6,1fr);gap:var(--s2)">""" + "".join(sw(v, l) for v, l in [("--bg","fond"),("--surface","surface"),("--surface-2","surface 2"),("--border","bordure"),("--muted","méta"),("--strong","texte fort"),("--run","en cours"),("--ok","fini"),("--warn","à toi"),("--bad","bloqué"),("--p3","à relire"),("--fill","action")]) + """</div></section>
<section><div class="h3">États</div><div style="display:flex;gap:var(--s4);align-items:center;flex-wrap:wrap">
  <span style="display:flex;gap:6px;align-items:center"><span class="st"></span>À faire</span><span style="display:flex;gap:6px;align-items:center"><span class="st doing"></span>En cours</span><span style="display:flex;gap:6px;align-items:center"><span class="st done"></span>Fini</span><span style="display:flex;gap:6px;align-items:center"><span class="st you"></span>À toi</span><span style="display:flex;gap:6px;align-items:center"><span class="st live"></span>Agent actif</span>
  <span class="badge block">Bloqué</span><span class="badge review">À relire</span><span class="badge you">À toi</span></div></section>
<section><div class="h3">Boutons · un seul principal par écran</div><div style="display:flex;gap:var(--s2);align-items:center"><span class="btn primary"><i data-i="plus"></i>Nouvel élément</span><span class="btn">Fusionner</span><span class="btn ghost">Plus tard</span><span class="btn sm">Petit</span><span class="kbd" style="margin:0">Ctrl K</span></div></section>
<section style="grid-column:1/-1"><div class="h3">Ligne dense · 36 px (actions au survol)</div><div class="box" style="padding:0">
  <div class="row"><span class="st doing"></span><span class="title">Corrige le parseur SSE Gemini</span><span class="badge review">À relire</span><span class="proj"><span class="pdot p1"></span>tomorrow-code</span><span class="meta">il y a 42 min</span></div>
  <div class="row hover" style="border-bottom:0"><span class="st"></span><span class="title">Pagination par colonne de /api/backlog</span><span class="hov"><span class="btn sm">Démarrer</span><span class="btn ghost sm">…</span></span><span class="proj"><span class="pdot p1"></span>tomorrow-code</span><span class="meta">hier 18:04</span></div></div></section>
<section><div class="h3">En-tête de page · 56 px + barre 44 px</div><div class="box" style="padding:0;overflow:hidden"><div class="ph" style="padding:0 var(--s4)"><h1>Sessions</h1><span class="count">48</span><div class="acts"><span class="btn primary"><i data-i="plus"></i>Nouvelle session</span></div></div><div class="tb" style="padding:0 var(--s4);border:0"><span class="filter" style="width:220px"><i data-i="search"></i>Filtrer…</span><span class="chip">en cours</span></div></div></section>
<section><div class="h3">État vide · icône, une phrase, une action</div><div class="box" style="padding:var(--s6);display:flex;flex-direction:column;align-items:center;gap:var(--s3)"><i data-i="inbox" style="width:24px;height:24px"></i><span class="muted">Rien ne t'attend.</span><span class="btn">Lancer une session</span></div></section>
<section><div class="h3">Toast · un seul, bas gauche, 4 s</div><div style="position:relative;height:56px"><div class="toast" style="left:0;bottom:8px">Élément archivé<span class="btn sm"><i data-i="undo"></i>Annuler</span></div></div></section>
<section><div class="h3">Dates</div><div class="meta" style="display:flex;flex-direction:column;gap:4px;font-size:13px"><span>à l'instant · il y a 5 min · il y a 3 h</span><span>hier 14:32 · lundi 09:10</span><span>11 déc. · 3 mars 2025 (année si différente)</span><span>date absente : rien</span></div></section>
</div>"""
page("design-system.html", "Design system", "", DS)
