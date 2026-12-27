# Règles de fonctionnement

Ce projet est une application, pas un jeu : il n'y a pas d'original à imiter. Ces valeurs sont des choix de conception.

| Règle | Valeur | Origine |
|---|---|---|
| Nouvelle recherche | toutes les 6 h, appli ouverte | choix (src/worker.rs) |
| Prix accepté | 0 uniquement (remise de 100 %) | demande de la personne (src/feeds.rs) |
| Commande Epic | « Add to library » si tous les prix affichés valent 0, « Place order » si chaque « Total » vaut 0 | capture de la personne, choix de sécurité (src/zero.js) |
| Steam | seulement le formulaire « licence gratuite » | page Steam, 26/12/2026 (src/claim.js) |
| GOG | bouton du cadeau, puis vérification du statut | page d'accueil GOG, 26/12/2026 (src/claim.js) |
| Ajout en arrière-plan | fenêtre jamais affichée ; après 90 s ou si une date de naissance est demandée, le jeu est laissé avec un bouton « Terminer » | estimé (src/browser.rs) |
| Abandon | après 10 min, nouvel essai à la recherche suivante | estimé (src/browser.rs) |
| Pays des offres | France | estimé d'après la langue de la demande |
| Coffre | AES-256-GCM, mot de passe de 8 caractères minimum, PBKDF2 600 000 tours | choix de sécurité (src/vault.rs) |
| Coffres multiples | plusieurs coffres nommés (et renommables depuis la liste) dans « data » (un fichier .bin + un .nom par coffre), chacun avec ses propres comptes et son mot de passe ; « Changer de coffre » reverrouille | demande de la personne (src/vault.rs, src/main.rs) |
| Erreurs de mot de passe | à la 3e de suite (comptées même après redémarrage), le coffre est écrasé puis supprimé, sans récupération | demande de la personne (src/vault.rs) |
| Copie du dossier « data » | illisible sans un secret gardé par Windows pour ce compte (hors du dossier), détruit à l'effacement ; sur un autre PC il faut un coffre neuf | demande de la personne (src/vault.rs) |
| itch.io | formulaire « Claim » de la page de téléchargement gratuite, puis vérification | page itch.io, 26/12/2026 (src/claim.js) |
| IndieGala | bouton « Add to library » des freebies, puis vérification | page IndieGala, 26/12/2026 (src/claim.js) |
