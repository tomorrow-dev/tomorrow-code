# activity : le retour d'action, un seul pour tout le produit

Toute action de la personne (réglage, décision, modification dans Travail, commande « Dis-moi », ajout, déplacement)
passe par `act()`. Elle pose une ligne « Saving… » (« Enregistrement… »), puis « Saved » (« Enregistré ») ou
« Refused » (« Refusé », la raison en une phrase, un bouton qui corrige, « Retry »). Rien ne remonte la page, rien ne
fait perdre le focus ni le scroll : la valeur change sur place.

```tsx
import { ActMark } from "../../activity/Activity";
import { act, post } from "../../activity/store";

// Un réglage : la valeur change à l'écran tout de suite, revient seule si le daemon refuse.
function setAutonomy(next: string) {
  const prev = settings.autonomy;
  void act({
    label: t("settings.autonomy_set", { value: next }),
    target: "autonomy", // l'élément coché : <ActMark target="autonomy" />
    key: "settings", // les actions d'une même clé partent dans l'ordre
    apply: () => {
      setSettings("autonomy", next); // mise à jour sur place (store Solid), pas de remontage
      return () => setSettings("autonomy", prev); // rétablit l'ancienne valeur (refus ou « Annuler »)
    },
    run: () =>
      post("/api/settings", {
        method: "PUT",
        headers: JSON_HEADERS,
        body: JSON.stringify({ autonomy: next }),
      }),
    // run rend null/undefined quand c'est pris, ou la raison (string / false / exception) quand c'est refusé.
    undo: () =>
      post("/api/settings", {
        method: "PUT",
        headers: JSON_HEADERS,
        body: JSON.stringify({ autonomy: prev }),
      }),
    fix: { label: t("settings.open_budget"), run: () => navigate("/capacity") }, // optionnel
  });
}

// Dans la page, à côté du champ :
<label>
  {t("settings.autonomy")} <ActMark target="autonomy" />
</label>;
```

## API (`store.ts`)

- `act({ label, run, apply?, undo?, undoMs?, holdMs?, key?, target?, fix? })` : résout `true` si pris.
  - `run` : `null`/`undefined`/`true` = pris ; une `string` (la raison), `false` ou une exception = refusé.
  - `apply` : applique la nouvelle valeur tout de suite, rend la fonction qui remet l'ancienne.
  - `undo` : l'inverse de `run`, « Annuler » pendant `undoMs` (4 s) après la prise, dans le toast.
  - `holdMs` : retient l'envoi ; « Annuler » ne fait alors que rétablir l'ancienne valeur (décisions de l'accueil).
  - `key` : sérialise les actions d'une même clé.
  - `target` : l'élément modifié ; `markOf(target)` et `<ActMark>` montrent chargement, coche ou croix.
- `post(url, init)` : requête au daemon sans toast propre, rend la raison du refus ou `null`.
- `acts()`, `runningCount()`, `saved()` (historique borné à 100, `localStorage`, page Journal, « Mes actions »).
- `unread()` : les refus pas encore vus ; la pastille de la cloche y ajoute les décisions du délai et les notices
  arrivées depuis la dernière ouverture (`unseen(secs)`).
- `decided()`, `refreshDecided()`, `undoDecided(d)` : « Décidé pour toi » (`/api/summary`, champ `decided`), en tête
  de la cloche ; « Annuler » défait l'effet quand il a un inverse, sinon « Redemander » remet seulement la question.
- `openActivity`, `closeActivity`, `toggleActivity` (raccourci `Alt A`).

Un refus ou une action annulable passe par le toast (`toast()` de `ui.ts` : un seul à la fois, en bas à gauche, 4 s,
répétitions fusionnées en « ×N ») ; un succès attendu reste silencieux. L'historique est dans la cloche du rail
(`Bell`, pastille des refus non vus) qui l'ouvre dans `ui/Panel` (`Activity`, monté dans `shell/Shell.tsx`, `Échap`
le ferme). Une région `role="status"` annonce la dernière action.
