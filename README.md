<div align="center">

<img src="docs/icone.png" width="120" alt="Icône de l'application : une pomme de terre">

# Potatoe Free Game Claimer

**Trouve les jeux PC offerts en ce moment et les ajoute à vos bibliothèques.**

![Version](https://img.shields.io/badge/version-1.6.2-84BEA0)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4)
![Rust](https://img.shields.io/badge/Rust-édition%202024-B7410E?logo=rust&logoColor=white)
![Interface](https://img.shields.io/badge/interface-egui-84BEA0)
![Chiffrement](https://img.shields.io/badge/coffres-AES--256--GCM-444B57)

[Fonctionnalités](#-fonctionnalités) · [Captures](#-captures-décran) · [Installation](#-installation) · [Utilisation](#-utilisation) · [Sécurité](#-sécurité) · [Limites](#-limites-à-connaître)

<img src="docs/jeux.png" width="900" alt="Fenêtre principale : comptes connectés à gauche, liste des jeux offerts avec miniatures à droite">

<sub>Comptes et statuts fictifs, pour la démonstration.</sub>

</div>

## 🥔 En bref

Epic, Steam, GOG et d'autres boutiques offrent régulièrement des jeux, souvent pour quelques jours seulement. Cette application Windows les rassemble dans une seule liste, avec leur prix habituel et leur date de fin. Vous connectez vos comptes une fois, puis vous ajoutez les jeux en un clic, ou automatiquement si vous cochez l'option.

Elle ne retient que les jeux à **0**, c'est-à-dire avec une remise de 100 %.

## ✨ Fonctionnalités

| | |
|---|---|
| 🔎 **Recherche groupée** | Interroge Epic Games, Steam et GamerPower en même temps, à l'ouverture du coffre puis toutes les 6 h tant que l'appli est ouverte. |
| 🎁 **Ajout en un clic** | Ajoute le jeu à votre bibliothèque dans une fenêtre invisible, puis vérifie le résultat. |
| 🤖 **Ajout automatique** | Ajoute tout seul les nouveaux jeux des comptes connectés. **Désactivé par défaut.** |
| 🖼️ **Liste claire** | Miniature, prix habituel et date de fin de chaque jeu, classés par boutique. |
| 🎛️ **Filtres** | Masquez des plateformes ou les jeux déjà dans votre bibliothèque. |
| 🎨 **Thèmes** | Patate (sombre), Clair, Océan ou Ambre, au choix. |
| 🔔 **Mises à jour** | L'appli cherche une nouvelle version au démarrage. En un clic, elle la télécharge depuis GitHub, vérifie son empreinte, puis se remplace et redémarre. Rien ne s'installe sans votre clic. |
| 🔐 **Coffres chiffrés** | Plusieurs coffres nommés, chacun avec ses comptes et son mot de passe. |
| 🙋 **Reprise à la main** | Si une boutique demande un captcha ou une date de naissance, le bouton « Terminer » vous laisse finir. |

### 🏪 Boutiques prises en charge

| Boutique | Source des offres | Ajout à la bibliothèque |
|---|---|:---:|
| Epic Games | Epic et GamerPower | ✅ |
| Steam | Steam et GamerPower | ✅ |
| GOG | GamerPower | ✅ |
| itch.io | GamerPower | ✅ |
| IndieGala | GamerPower | ✅ |
| Autres | GamerPower | 🔗 ouvre la page du jeu |

Certaines offres Steam sont des clés à retirer sur un autre site. Elles sont signalées et ne s'ajoutent pas automatiquement.

## 📸 Captures d'écran

| Choisir un coffre | Créer un coffre | Ouvrir un coffre |
|:---:|:---:|:---:|
| <img src="docs/coffres.png" alt="Liste des coffres, avec les boutons Renommer et Ouvrir"> | <img src="docs/creation.png" alt="Formulaire de création : nom et mot de passe à saisir deux fois"> | <img src="docs/ouverture.png" alt="Saisie du mot de passe, avec le nombre d'essais restants"> |

**Onglet Paramètres** : thème, plateformes affichées, jeux déjà possédés, mises à jour et notes de version.

<img src="docs/parametres.png" width="900" alt="Onglet Paramètres : choix du thème, une case par plateforme et option pour cacher les jeux possédés">

**Notes de version**, dans les Paramètres

<img src="docs/notes.png" width="900" alt="Notes de version dans les Paramètres, de la 1.6.2 aux versions précédentes">

**Thème Clair**

<img src="docs/theme-clair.png" width="900" alt="Liste des jeux offerts avec le thème Clair">

## 📦 Installation

### Télécharger

Prenez le fichier `.exe` de la [dernière version](https://github.com/TikGaming/potato-claimer/releases/latest) et lancez-le : c'est un seul fichier, sans installateur.

> [!NOTE]
> Le programme n'est pas signé : Windows peut afficher un avertissement SmartScreen au premier lancement. Vous pouvez comparer l'empreinte SHA-256 du fichier avec celle indiquée sur la page de la version, ou compiler l'appli vous-même.

### Compiler

**Il vous faut :**

- Windows 10 ou 11
- [Rust](https://rustup.rs) 1.95 ou plus récent, avec les outils de compilation C++ de Visual Studio
- [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), déjà présent sur Windows 11

```powershell
git clone https://github.com/TikGaming/potato-claimer.git
cd potato-claimer
cargo build --release
```

Le programme se trouve ensuite ici : `target\release\jeux-gratuits.exe`.

## 🚀 Utilisation

1. **Créez un coffre** avec un nom et un mot de passe d'au moins 8 caractères.
2. **Connectez vos comptes.** Vous tapez vos identifiants sur la page de la boutique elle-même.
3. **Parcourez la liste**, puis cliquez sur « Ajouter ».
4. **Cochez « Ajouter automatiquement »** si vous voulez laisser l'appli s'en charger.

Dans l'onglet « Paramètres », vous choisissez ce que la liste affiche. Masquer une plateforme n'arrête pas l'ajout automatique de ses jeux : pour cela, déconnectez le compte.

> [!IMPORTANT]
> Avec l'ajout automatique, l'appli valide les ajouts à votre place : vous certifiez avoir plus de 18 ans et acceptez les contrats de licence des jeux.

## ⚙️ Comment ça marche

```mermaid
flowchart LR
    A[Epic Games] --> D[Liste des jeux à 0]
    B[Steam] --> D
    C[GamerPower] --> D
    D --> E{Compte connecté ?}
    E -- Non --> F[Invite à se connecter]
    E -- Oui --> G[Page de la boutique]
    G --> H{Toujours gratuit ?}
    H -- Non --> I[Abandon]
    H -- Oui --> J[Ajout, puis vérification]
    G -- Captcha ou âge --> K[Bouton Terminer]
```

**Garde-fous contre un achat par erreur**

- **Epic Games :** la commande n'est validée que si tous les prix ou totaux affichés valent 0.
- **Steam :** seul le formulaire « licence gratuite » est utilisé, jamais le panier.
- **Toutes les boutiques :** l'adresse du jeu doit appartenir au vrai site de la boutique, en HTTPS.

## 🔒 Sécurité

| Protection | Détail |
|---|---|
| Chiffrement | AES-256-GCM, clé dérivée par PBKDF2-HMAC-SHA256 (600 000 tours) |
| Mots de passe des boutiques | Tapés sur leur site ; l'appli ne les lit pas et ne garde que la session, chiffrée |
| Coffre copié sur un autre PC | Illisible : il faut aussi un secret protégé par votre session Windows |
| Trois erreurs de suite | Le coffre est écrasé puis supprimé |

> [!WARNING]
> Après **3 mots de passe faux de suite**, le coffre et ses comptes connectés sont effacés définitivement, même si l'appli a été relancée entre-temps. Un mot de passe oublié ne se récupère pas.

L'appli contacte les boutiques, GamerPower, les serveurs d'images des jeux et GitHub (recherche de mise à jour).

Les coffres sont rangés dans `%LOCALAPPDATA%\Jeux gratuits`. Ils protègent contre une personne qui essaie des mots de passe ou copie vos fichiers, **pas** contre un logiciel malveillant déjà présent sur votre session Windows.

## 🚧 Limites à connaître

- Les offres Epic et Steam sont celles affichées pour la **France**.
- L'interface est en français uniquement.
- L'ajout dépend des pages des boutiques : si l'une d'elles change, il peut cesser de fonctionner.
- Certaines boutiques peuvent interdire l'automatisation. Consultez leurs conditions avant d'activer l'ajout automatique.

## 🛠️ Développement

```powershell
cargo test
node --test src/claim.test.mjs src/zero.test.mjs
```

| Fichier | Rôle |
|---|---|
| `src/main.rs` | Interface |
| `src/feeds.rs` | Recherche des jeux offerts |
| `src/worker.rs` | Tâches de fond : recherche, connexion, ajout |
| `src/browser.rs` | Fenêtre des boutiques (WebView2) |
| `src/claim.js`, `src/zero.js` | Ajout du jeu et vérification du prix à 0 |
| `src/vault.rs` | Coffres chiffrés |

Les choix de fonctionnement sont détaillés dans [MECHANICS.md](MECHANICS.md).

## 💛 Crédits

Offres des autres boutiques : [GamerPower](https://www.gamerpower.com). Interface : [egui](https://github.com/emilk/egui).

Projet indépendant, sans lien avec Epic Games, Valve, GOG, itch.io ou IndieGala. Les noms, marques et images des jeux appartiennent à leurs propriétaires.
