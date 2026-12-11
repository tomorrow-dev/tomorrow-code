export const fr = {
  "new.hello_day": "Bonjour",
  "new.hello_evening": "Bonsoir",
  "new.running": "{n} session(s) au travail",
  "new.waiting": "{n} décisions t'attendent",
  "new.project_setting": " (réglage du projet)",
  "new.this_session": " (pour cette session)",
  "new.next.cautious": "Tu suis le travail · chaque action risquée te sera demandée",
  "new.next.balanced":
    "Quelques questions groupées dans T'attend · puis l'agent avance seul dans les règles · livraison avec preuves",
  "new.next.autonomous":
    "L'agent avance seul jusqu'à la livraison · seuls la fusion et ce que tu as réservé te reviennent",
  "new.full": "Les {cap} places de {project} sont prises : elle démarre dès qu'une se libère.",
  "new.change_cap": "Changer le plafond",
  "new.detached": "tête détachée",
  "new.git_ahead": "{n} en avance",
  "new.git_changed": "{n} fichier(s) modifié(s)",
  "new.waiting_sessions": "{n} sessions attendent",
  "new.last_sessions": "Dernières sessions du dossier",
  "new.resume_enter": "Entrée reprend la première",
  "new.what_starters": "les suggestions",
} as const;

export const en: Record<keyof typeof fr, string> = {
  "new.hello_day": "Good morning",
  "new.hello_evening": "Good evening",
  "new.running": "{n} session(s) working",
  "new.waiting": "{n} decisions wait for you",
  "new.project_setting": " (project setting)",
  "new.this_session": " (for this session)",
  "new.next.cautious": "You follow the work · every risky action will be asked",
  "new.next.balanced":
    "A few grouped questions in Waits for you · then the agent goes on within the rules · delivery with proofs",
  "new.next.autonomous":
    "The agent goes on until delivery · only the merge and what you reserved come back to you",
  "new.full": "The {cap} slots of {project} are taken: it starts as soon as one frees up.",
  "new.change_cap": "Change the cap",
  "new.detached": "detached head",
  "new.git_ahead": "{n} ahead",
  "new.git_changed": "{n} file(s) changed",
  "new.waiting_sessions": "{n} sessions waiting",
  "new.last_sessions": "Last sessions of the folder",
  "new.resume_enter": "Enter resumes the first",
  "new.what_starters": "the suggestions",
};
