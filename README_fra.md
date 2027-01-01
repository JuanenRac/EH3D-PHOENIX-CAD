<!-- =============================================================================
EH3D-PHOENIX-CAD
Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
GPL-3.0-or-later - see LICENSE
============================================================================= -->

<p align="center">
  <img src="images/EH3D_PHOENIX_CAD_BANNER.svg" alt="EH3D-PHOENIX-CAD banner" width="100%">
</p>

# <img src="images/brand/icon-64.png" alt="" width="40" height="40" align="absmiddle"> EH3D-PHOENIX-CAD
<p align="center"><a href="README.md">🇺🇸 English</a> | <a href="README_spa.md">🇪🇸 Español</a> | 🇫🇷 <b>Français</b> | <a href="README_ita.md">🇮🇹 Italiano</a> | <a href="README_deu.md">🇩🇪 Deutsch</a> | <a href="README_zho.md">🇨🇳 中文</a> | <a href="README_jpn.md">🇯🇵 日本語</a> | <a href="README_por.md">🇵🇹 Português</a></p>

### EH3D-PHOENIX-CAD : prévu comme un CAD mécanique paramétrique centré sur la conception de boîtiers, de châssis et de dissipateurs thermiques. Un premier modèle de boîtiers existe sous forme de bibliothèque avec une fenêtre qui n'a jamais été ouverte sur un écran ; rien n'a été exécuté sur une machine.

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL%203.0--or--later-blue.svg" alt="GPL 3.0 or later">
  <img src="https://img.shields.io/badge/Stack-Rust%20%2B%20Markdown%20%2B%20Python-blue.svg" alt="Rust, Markdown and Python">
  <img src="https://img.shields.io/badge/Languages-8-00E5FF.svg" alt="Languages">
  <img src="https://img.shields.io/badge/Tests-2424-2EA043.svg" alt="Tests">
  <img src="https://img.shields.io/badge/Version-0.2.7-0f6cbd.svg" alt="Version">
  <img src="https://img.shields.io/badge/Maturity-scaffolding-FFB020.svg" alt="Maturity">
</p>

---

**Vérification d'honnêteté - ce qui tourne aujourd'hui :** une bibliothèque Rust avec un boîtier paramétrique : longueurs en nanomètres entiers avec leur propre plage, trous dans les faces (ronds, fraisés, lamés, rectangulaires et ovales), arêtes arrondies et chanfreinées, paramètres écrits comme formules avec unités sur des variables, des constantes et d'autres paramètres (fractions exactes, dépassement contrôlé), opérations de changement structurées qui signalent les conflits et laissent le modèle intact, des colonnettes sous les trous de fixation d'une carte avec un couvercle vissé dessus, la recette du boîtier gardée dans le domaine mécanique du fichier de projet, un script de style OpenSCAD et un contrôle d'ajustement contre l'enveloppe d'une carte. Une fenêtre (egui, avec `--features gui`) montre l'arbre du modèle, les propriétés de chaque élément, une vue 3D et une vue de dessus (où l'on fait glisser des trous et des plots à la souris et où l'on mesure des distances et des angles ; le script, le fichier STEP et le rapport d'ajustement s'écrivent dans un fichier depuis un menu, jamais sur un fichier existant sauf si la case prévue est cochée ; un menu Rapports affiche le plan de coupe, le tableau des trous, le jeu entre les pièces, les positions, la masse et le centre de masse et le dessin d'une esquisse sous forme de texte dans les huit langues), et une commande `check` lit un projet et affiche ses mesures, son ajustement et l'état de chaque étape ; la logique de la fenêtre est testée sans écran. Elle a 2424 tests à elle et ils passent sur un ordinateur. Elle n'a été essayée que sur des modèles faits par ses propres tests ; la fenêtre n'a jamais été ouverte sur un écran et rien n'a été exécuté sur une machine, et le fichier STEP qu'elle écrit n'a été relu que par ce programme, et l'esquisse 2D (géométrie, contraintes, un solveur et une fenêtre pour la dessiner et la coter), qui est conservée dans le fichier de projet et dont les contours fermés peuvent être extrudés depuis une face ou découpés dans celle-ci comme étapes de la recette, n'a été essayée que sur des esquisses faites par ses propres tests et sa fenêtre n'a pas encore été ouverte sur un écran, tandis que les motifs de trous et de plots et les ailettes de refroidissement (avec une estimation simple de la chaleur qu'elles cèdent à l'air calme, comparée à aucune mesure) existent mais n'ont été essayés que sur des modèles faits par ses propres tests, et qu'il en va de même des pièces d'un catalogue (profilés coupés à une longueur, vis et équerres lus dans des fichiers de bibliothèque et placés dans le modèle, avec une nomenclature, une liste de coupe, le volume et la masse selon la densité de chaque matériau ; la bibliothèque des exemples est inventée), et qu'il en va de même des assemblages simples de ces pièces (une pièce placée contre une autre le long d'un axe avec un écart, un alignement ou un empilement, et un contrôle des pièces qui partagent du volume avec les formes exactes des profilés, des équerres et des vis, une vis étant permise à travers le trou d'une équerre ; les deux assemblages d'exemple sont inventés). Le solide du modèle peut être écrit en fichier STL (binaire ou texte, avec une surface fermée vérifiée contre le volume exact ; certaines formes sont refusées), et le plan, la face avant et le profil en dessins DXF et SVG, depuis le menu Exporter ou avec la commande `export` ; aucun de ces fichiers n'a été ouvert dans un trancheur, un logiciel de CAO ou un logiciel de dessin. Les fichiers STEP de solides faits de faces planes, de cylindres, de cônes et de sphères peuvent être lus (le profil d'une esquisse élevé en prisme est écrit comme tel), la masse et l'inertie de ce qui est lu sont calculées à partir de ses triangles, et un dessin DXF du boîtier peut porter la feuille d'un format de papier à une échelle normalisée ; aucun logiciel de CAO n'a ouvert ces fichiers. En ligne de commande, on peut vérifier un maillage pour l'impression (coques, genre, arêtes ouvertes, surfaces retournées, rayons de giration), le souder et le remettre à l'endroit ; on peut convertir des valeurs et des angles (pouces en fractions, degrés-minutes-secondes), lister des cercles de trous, répartir le coût d'une nomenclature avec une taxe, mesurer des points, comparer les réglages aux valeurs par défaut, résumer des esquisses et démarrer de nouveaux projets depuis des modèles ; rien de cela n'a été essayé sur une machine. On peut lire et écrire des fichiers d'autres programmes (paquets 3MF compressés, STL tolérant, PLY, OFF, faces DXF, STEP facetté et dessins SVG), convertir, mettre à l'échelle, tourner, symétriser et répéter des solides en réseaux, les couper par un plan ou une boîte et en tracer la section, et calculer les écarts et ajustements ISO 286 depuis une table comparée à des tables publiées par des fabricants (pas au texte de la norme) ; rien de cela n'a été essayé avec des fichiers d'autres programmes ni sur une machine. L'historique d'une conception est un graphe de dépendances (paramètres avec formules et unités, opérations sur des boîtes alignées sur les axes avec des booléennes exactes, une reconstruction qui ne fait que ce que touche une modification, une erreur avec un code pour chaque nœud et la commande `history-check`), le moteur numérique du solveur d'esquisses est un crate à part, et la fenêtre est organisée avec le cadre d'ancrage de la suite (panneaux que l'on peut retirer, remettre, déplacer, détacher et replier, espaces de travail et une barre de menus) ; cela n'a été essayé que sur des historiques faits par ses propres tests et la fenêtre n'a jamais été ouverte sur un écran. Les feuilles de plan 2D (vues des solides de l'historique avec arêtes visibles et cachées, cotes liées par identifiants aux nœuds de l'historique et aux esquisses qui suivent une modification et signalent les orphelines, calques, bulles liées à la nomenclature dérivée de l'historique avec des numéros d'article qui ne changent pas, des coupes hachurées et des détails, des tolérances ISO 286, des cotes en chaîne et ordonnées, un tableau des révisions, un cartouche, des vues interrompues, des notes avec ligne de repère, des attributs libres des pièces, des fichiers SVG, PDF et DXF, les commandes `drawing-check` et `drawing-export` et un panneau de la fenêtre) n'ont été essayées que sur des solides et des esquisses faits par leurs propres tests, et aucun fichier n'a été ouvert dans un logiciel de dessin. Un projet peut aussi vivre dans la branche `cad` d'un seul fichier `.eh3d` de la suite, où chaque programme garde sa propre branche : ce programme fait un boîtier autour de la carte que décrit la branche `pcb`, signale quand la carte a changé, déplace les plots avec leurs trous, vérifie que les empreintes des composants ont de la place, découpe les ouvertures des connecteurs et rend le STL, les faces à plat et les plots ; des sélecteurs sur les noms stables et un tableau des paramètres face à leurs limites le complètent. Le programme de cartes écrit cette description, mais aucune écrite par lui n'a été lue ici : ceci n'a été essayé qu'avec des cartes inventées par les tests. Le menu Fichier de la fenêtre ouvre, enregistre et liste les branches d'un tel fichier, garde l'original d'une importation et prend la carte pour le boîtier, et la commande `sketch-check` signale ce qui est faux ou presque juste dans un fichier d'esquisse ; rien de cela n'a été vu à l'écran ni essayé sur une vraie conception. Un projet peut garder des variantes (des valeurs nommées de ses variables) appliquées, vérifiées et exportées dans un fichier chacune, une cote d'une esquisse peut être de référence (elle se lit et ne fixe rien), et la fenêtre modifie le titre et la description d'un projet `.eh3d` et vérifie les signatures de ses branches avec des clés publiques approuvées ; seuls les tests l'ont essayé et les nouvelles fenêtres n'ont pas été vues sur un écran. Une variante peut aussi désactiver et activer des étapes, une variable peut suivre une cote de référence d'une esquisse, et les variantes s'écrivent et se relisent comme un tableau, avec leurs chiffres ; cela aussi n'a été essayé que par les tests. Le fichier STEP contient le modèle entier : les extrusions, les poches et les ailettes comme partie du boîtier, et les pièces placées et les corps de révolution et balayés avec leurs faces exactes (ce qui ne peut pas s'écrire ainsi, comme un cercle de révolution qui touche l'axe, comme solides à faces planes ; une sphère balayée sur une partie d'un tour est relue, et les couleurs des fichiers STL binaires et DXF sont montrées) ; aucun programme de CAO ne l'a ouvert. Des fichiers sont aussi échangés avec d'autres programmes : un dessin DXF avec ellipses, splines et blocs est lu comme une esquisse, les solides sont lus et écrits en glTF binaire, les fichiers de carte IDF 3.0 sont lus comme une carte puis réécrits, et `mesh-draft-check` dit si un solide se démoule d'un moule en deux parties. Tout cela n'a été essayé que par les tests, avec des fichiers faits par le programme lui-même ou écrits à la main. La fenêtre d’esquisse a des outils pour l’ellipse, la spline et la ligne tangente, et une extrusion ou une poche peut ne prendre que certains contours d’une esquisse ; rien de cela n’a été vu à l’écran.

---

> **État de la sûreté et de la sécurité :** ce dépôt en est à ses premiers pas et n'est pas un système de sûreté. Rien de ce qui est écrit ici ne remplace les limites, les verrouillages et l'arrêt d'urgence de la machine et de son contrôleur.

## 📋 En un coup d'œil

| | |
|---|---|
| Version | `0.2.7` |
| Maturité | Échafaudage |
| Tests | 2424 |
| Pile technique | Rust, Markdown, Python 3.10+ |
| Sur du matériel réel | Pas encore exécuté sur du matériel |

**Aller à  :** [Présentation](#-présentation) · [Architecture](#-architecture) · [Démarrage rapide](#-démarrage-rapide) · [Tests](#-tests) · [Structure du dépôt](#-structure-du-dépôt) · [Projets liés](#-projets-liés)

## 🚦 État du projet

Chaque ligne est une partie de ce dépôt et le feu dit où elle en est aujourd'hui. Elle est écrite d'après ce que le dépôt peut montrer (tests, compilations, exécutions), pas d'après ce qui est prévu.

🟢 Fait et vérifié · 🟡 Fonctionne, avec des limites connues · 🟠 À moitié fait ou pas encore vérifié · 🔴 Pas fait ou ne fonctionne pas

| Domaine | État | Ce que cela veut dire ici |
|---|---|---|
| Contrôles du dépôt | 🟡 | Le contrôle du dépôt, celui des images et les 4 tests de la base tournent dans la CI et réussissent. |
| Tests | 🟡 | Les 2424 tests de la bibliothèque Rust et les 4 de la base passent sur un ordinateur. Ils n'utilisent que des modèles faits par les tests eux-mêmes. |
| Matériel réel | 🟠 | Non exécuté sur une machine ni une carte : rien ici n'a été essayé sur du matériel. |
| Fonction prévue | 🟠 | En partie faite : un boîtier paramétrique avec trous, colonnettes et couvercle vissé, un script de style OpenSCAD, un contrôle d'ajustement et la recette du boîtier dans le fichier de projet existent, ainsi qu'un premier écrivain STEP dont seul ce programme a relu les fichiers ; une esquisse 2D avec contraintes, un solveur et une fenêtre pour la dessiner existe, est conservée dans le fichier de projet et peut être extrudée depuis une face ou découpée dans celle-ci, mais sa fenêtre n'a pas encore été ouverte sur un écran ; des motifs de trous et de plots et des ailettes de refroidissement avec une estimation de leur chaleur existent, essayés seulement sur des modèles faits par les tests ; les pièces d'un catalogue (profilés, vis et équerres de fichiers de bibliothèque) placées dans le modèle avec une nomenclature et la masse de chaque matériau existent, essayées seulement sur des pièces inventées ; des assemblages simples de ces pièces (une pièce placée contre une autre le long d'un axe et un contrôle des pièces qui partagent du volume) existent, essayés seulement sur des pièces inventées. Il existe des feuilles de plan 2D avec vues, cotes qui suivent le modèle, calques et bulles liées à la nomenclature, essayées seulement sur des solides faits par les tests. |
| Exigences | 🟠 | 45 exigences sont au stade prototype (FCAD-001 à FCAD-045, voir docs/REQUIREMENTS.md) et aucune n'est validée. |

## 🎯 Présentation

* **Prévu :** EH3D-PHOENIX-CAD veut être une CAO mécanique paramétrique centrée sur la conception de boîtiers, de châssis et de dissipateurs, comme bibliothèque avec fenêtre, avec une ligne de commande et, quand il y a lieu, un type de tâche du serveur. La bibliothèque existe avec un premier boîtier paramétrique, une fenêtre qui montre son arbre, ses propriétés, une vue 3D et une vue de dessus, où l'on fait glisser des trous et des plots à la souris et où l'on mesure des distances et des angles (jamais ouverte sur un écran) et une commande `check` ; la tâche du serveur n'existe pas encore, les ailettes de refroidissement (avec une estimation de leur chaleur) ne sont pas dans le fichier STEP, et le fichier STEP n'a été relu que par ce programme.
* **Pièces jointes du projet :** la fenêtre a le panneau « Pièces jointes » de la suite (Affichage, ou *Fichier > Projet de la suite*) : les fiches techniques, manuels et autres fichiers du projet `.eh3d` sont listés, joints (un fichier ou seulement un lien), liés à un composant, extraits et retirés après une question, et affichés à côté de la liste ; les programmes, scripts et types inconnus demandent avant de quitter le projet, rien n'est téléchargé et les paquets contiennent la bibliothèque PDF (PDFium) avec ses licences. Essayé uniquement par les tests, jamais sur un écran.
* **Les fichiers d'autres programmes vus à l'intérieur :** une pièce jointe 3D ou DXF plane du projet, l'original conservé par une importation ou un fichier du disque (*Fichier > Voir un fichier 3D ou DXF*, `--viewer FICHIER`) est montré en solide ombré ou en lignes, avec sa taille, son volume s'il est fermé, s'il tient dans le boîtier, des vues droites et la distance entre deux sommets. Rien n'est écrit ; les limites sont la section `[model_view]`. La surface peut être lissée entre ses arêtes vives et, coupée pour voir l'intérieur, refermée par une face hachurée dont l'aire est donnée. La coupe peut être inclinée par rapport à son axe, et la section se mesure (largeur, hauteur, contour, aire et distances sur elle).
* **Signer le projet de la suite :** *Projet de la suite > Signer le projet de la suite* et les commandes `eh3d-keygen` et `eh3d-sign` signent la branche `cad` ou tout le projet avec un fichier de clé secrète Ed25519 qui n'est que lu ; avant que la fenêtre écrive ce qui retirerait une signature, elle demande (Entrée et Échap n'écrivent rien) ; les commandes ne demandent pas, elles disent qu'elle a été retirée. Le fichier de clé peut être protégé par un mot de passe (la fenêtre crée ainsi les nouvelles clés et propose de protéger une ancienne ; un nouveau mot de passe compte au moins 12 caractères, et une clé déjà protégée par un plus court s'ouvre toujours), seul le chemin de la clé est mémorisé, et la signature d'une autre clé n'est remplacée qu'avec votre accord.
* **Chiffrer une branche :** les commandes `eh3d-encrypt` et `eh3d-decrypt` (aussi dans la fenêtre, avec une case de mot de passe) placent la branche `cad` ou `docs/cad` du projet de la suite sous un mot de passe d'au moins 12 caractères et l'écrivent de nouveau en clair. La fenêtre ouvre un fichier dont une branche est chiffrée en demandant son mot de passe, qu'elle garde en mémoire seulement tant que le projet est ouvert (jamais dans un fichier, un journal ou les réglages) et efface à la fermeture, et l'enregistrement réécrit la branche chiffrée ; les autres commandes lisent et enregistrent une branche chiffrée avec `--password-stdin` (pas celles du serveur) ; les noms et les tailles de ses fichiers restent visibles et un mot de passe oublié ne peut pas être récupéré. Le chiffrement n'a pas eu de relecture indépendante.
* **Projets avec un historique d'opérations :** la fenêtre modifie le boîtier d'un tel projet et l'enregistre sans toucher à l'historique ; un historique d'une version plus récente ou endommagé ouvre le projet en lecture seule et dit pourquoi.
* **Un projet enregistré par un autre programme n'est pas écrasé :** la fenêtre garde une marque de ce qu'elle a ouvert ou enregistré ; si un autre programme a écrit le fichier `.eh3d` entre-temps, elle n'écrit rien et propose de le relire ou d'enregistrer sous un autre nom.
* **Copies de récupération du travail non enregistré :** toutes les 5 minutes (`autosave.minutes`, 0 le désactive), la fenêtre écrit une copie à côté du dessin, jamais par-dessus, et la propose la fois suivante si elle est plus récente ; enregistrer ou abandonner la supprime. La copie d'un fichier `.eh3d` chiffré est chiffrée elle aussi. Un dessin sans nom est copié dans le dossier des réglages de l'utilisateur. Essayé uniquement par les tests, jamais sur un écran.

## 🧩 Rôle dans EH3D

EH3D-PHOENIX-CAD fait partie de la famille PHOENIX de l'EH3D Fabrication Suite. Ce qu'il fera, ce qu'il ne fera pas encore, ses exigences et ses relations avec d'autres dépôts sont décrits dans le dossier `docs/`.

<p align="center">
  <img src="images/screens/fr/phoenix-cad-01-box.png" alt="EH3D-PHOENIX-CAD window" width="49%">
  <img src="images/screens/fr/phoenix-cad-02-sketch.png" alt="EH3D-PHOENIX-CAD sketch" width="49%">
  <img src="images/screens/fr/phoenix-cad-03-view.png" alt="EH3D-PHOENIX-CAD view of a 3D file cut open" width="49%">
  <img src="images/screens/fr/phoenix-cad-04-signature.png" alt="EH3D-PHOENIX-CAD signing the suite project" width="49%">
</p>

## 🏛️ Architecture

<p align="center">
  <img src="images/architecture.svg" alt="Architecture de EH3D-PHOENIX-CAD : qui l'utilise, ce qu'il contient et de quoi il dépend" width="100%">
</p>

Comment les parties de ce dépôt s'articulent : qui l'utilise, ce qu'il contient et de quoi il dépend. L'image est dessinée à partir de `docs/architecture.json` et vérifiée par rapport au code.

## 🚀 Démarrage rapide

Il faut Python 3.10 ou plus récent ; il n'y a rien à installer.

```bash
python -I tools/ci_validate.py
python -I tools/make_architecture.py --check
python -I tools/make_structure.py --check --readmes
python -I -m unittest discover -s tools -p "test_*.py"
```

Pour essayer le programme (il faut Rust ; la fenêtre demande `--features gui`) :

```bash
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/box.phoenixproj
cargo run -p eh3d-phoenix-cad -- eh3d-save crates/eh3d-phoenix-cad/examples/box.phoenixproj job.eh3d
cargo run -p eh3d-phoenix-cad -- eh3d-info job.eh3d
cargo run -p eh3d-phoenix-cad -- eh3d-keygen --out mine.key
cargo run -p eh3d-phoenix-cad -- eh3d-sign job.eh3d --key mine.key
cargo run -p eh3d-phoenix-cad -- variants job.eh3d --check --text
cargo run -p eh3d-phoenix-cad -- variants job.eh3d --figures
cargo run -p eh3d-phoenix-cad -- variables job.eh3d --text
cargo run -p eh3d-phoenix-cad -- select job.eh3d "edges|Z"
cargo run -p eh3d-phoenix-cad -- params job.eh3d --text
cargo run -p eh3d-phoenix-cad -- panels job.eh3d faces.svg
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/plate.phoenixproj
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- bill crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- library crates/eh3d-phoenix-cad/examples/chassis.phoenixlib
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- interference crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- balance crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- sketch-export crates/eh3d-phoenix-cad/examples/box.phoenixsketch --format dxf --out box-sketch.dxf
cargo run -p eh3d-phoenix-cad -- sketch-export crates/eh3d-phoenix-cad/examples/box.phoenixsketch --format dxf --tool-diameter "1 mm" --tool-side inside --out box-path.dxf
cargo run -p eh3d-phoenix-cad -- holes crates/eh3d-phoenix-cad/examples/box.phoenixproj --tools
cargo run -p eh3d-phoenix-cad -- placements crates/eh3d-phoenix-cad/examples/assembly.phoenixproj --explode 50
cargo run -p eh3d-phoenix-cad -- clearance crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- cutplan crates/eh3d-phoenix-cad/examples/frame.phoenixproj --text
cargo run -p eh3d-phoenix-cad -- holes crates/eh3d-phoenix-cad/examples/box.phoenixproj --text --lang es
cargo run -p eh3d-phoenix-cad -- balance crates/eh3d-phoenix-cad/examples/frame.phoenixproj --lang de
cargo run -p eh3d-phoenix-cad -- revolve crates/eh3d-phoenix-cad/examples/plate.phoenixproj --axis y --angle 90 --material PLA
cargo run -p eh3d-phoenix-cad -- export crates/eh3d-phoenix-cad/examples/box.phoenixproj --format stl --out box.stl
cargo run -p eh3d-phoenix-cad -- export crates/eh3d-phoenix-cad/examples/box.phoenixproj --format svg --view front --out box-front.svg
cargo run --release -p eh3d-phoenix-cad --features gui -- crates/eh3d-phoenix-cad/examples/box.phoenixproj
cargo run --release -p eh3d-phoenix-cad --features gui -- gui crates/eh3d-phoenix-cad/examples/box.phoenixproj --shot box.png
cargo run --release -p eh3d-phoenix-cad --features gui -- gui crates/eh3d-phoenix-cad/examples/box.phoenixsketch --view sketch --shot sketch.png
```

Dans la fenêtre, une section `[key]` du fichier de réglages (`--config`, ou `settings-phoenix-cad.cfg` dans le dossier de l'utilisateur) change les touches des entrées des menus, par exemple `tools.variants = Ctrl+K` ou `none` ; une ligne qui prend la touche d'une autre entrée, qui pourrait être tapée dans une zone de texte ou qui utilise Échap, Entrée, Suppr, Retour arrière ou Ctrl+A est refusée et la barre d'état dit pourquoi. Un projet ordinaire ou un fichier d'esquisse modifié par un autre programme n'est pas écrasé sans un second enregistrement. **Outils > M'informer des nouvelles versions** (désactivé tant que vous ne l'activez pas) demande à GitHub, au plus une fois par jour, la dernière publication et vérifie son enregistrement signé ; rien n'est téléchargé ni installé et rien sur vous ni sur vos fichiers n'est envoyé.

## 🧪 Tests

La bibliothèque Rust a 2424 tests (`cargo test`) et la base en a 4 (`python -I -m unittest discover -s tools -p "test_*.py"`) ; tous réussissent sur un ordinateur. La CI exécute le contrôle du dépôt, celui des images, les tests de la base et, pour le code Rust, la vérification du format, clippy avec les avertissements comme erreurs et les tests sous Linux et Windows, et contrôle aussi la fenêtre avec clippy (`--features gui`). Le chiffre ci-dessus compte aussi les exemples de la documentation, et la CI échoue quand les README en annoncent un autre.

## 🏗️ Compilation et publication

La version se trouve dans le fichier `VERSION` et dans `eh3d.project.json`, et chaque version a son entrée dans [CHANGELOG.md](CHANGELOG.md). Le programme se compile avec `cargo build --release` (la fenêtre avec `--features gui`) ; les versions sont publiées sur GitHub.

## 📂 Structure du dépôt

<p align="center">
  <img src="images/repository-structure.svg" alt="Structure du dépôt EH3D-PHOENIX-CAD" width="100%">
</p>

<details>
<summary>Version texte de l'arborescence</summary>

```text
EH3D-PHOENIX-CAD/
├── docs/
│   ├── architecture.json structure.json         les données des deux images
│   ├── SCOPE.md REQUIREMENTS.md                 ce qui est prévu et ses exigences
│   ├── DEPENDENCIES.md THREAT_MODEL.md          relations avec d'autres dépôts et modèle de menaces
│   ├── DECISIONS.md STATUS.md                   décisions applicables ici et état honnête
│   ├── NOT_YET.md RULES.md                      idées pour plus tard et règles d'écriture du code
│   ├── ERROR_CODES.md                           les codes de diagnostic PHOENIX-<ZONE>-<NNN>
│   ├── EXPRESSIONS.md                           le langage des formules des paramètres
│   ├── PROJECT_DOMAIN.md                        la recette du boîtier dans le fichier de projet
│   ├── SKETCH.md                                l'esquisse 2D : contraintes, solveur, fichier de projet et extrusions
│   ├── HISTORY.md                               l'historique en graphe, les solides de prismes et le crate du solveur
│   ├── DRAWING.md                               les feuilles de plan : vues, cotes, bulles et calques
│   ├── CATALOG.md                               le catalogue de pièces : bibliothèques, nomenclature, liste de coupe
│   ├── ASSEMBLY.md                              assemblages simples : contraintes et interférences
│   ├── BOARD_INTERCHANGE.md                     la carte et le boîtier dans un fichier .eh3d
│   ├── EXPORT.md                                les exports : solide STL, dessins DXF et SVG
│   └── adr/                                     les décisions acceptées
├── Cargo.toml Cargo.lock                        l'espace de travail Rust et ses dépendances verrouillées
├── rust-toolchain.toml                          la toolchain Rust épinglée
├── crates/                                      modèle : boîtier, pièces, esquisses, historique, solveur, script, fenêtre
├── AGENTS.md                                    règles pour quiconque modifie le dépôt
├── tools/                                       le contrôle du dépôt, ses tests et les outils des images
├── images/                                      bannière et images d'Architecture et de Structure du dépôt
├── .github/                                     workflows de CI et du tableau de bord, modèles d'issues et de pull requests
├── eh3d.project.json                            manifeste : version, rôle, maturité et commande de compilation
├── VERSION                                      la version du dépôt
├── CHANGELOG.md                                 ce qui a changé dans chaque version
├── SECURITY.md SUPPORT.md                       signaler une vulnérabilité et poser des questions
└── CONTRIBUTING.md CODE_OF_CONDUCT.md LICENSE   contribuer, code de conduite et licence
```

</details>

## 🗺️ Feuille de route et limites connues

**Limites connues aujourd'hui**

* Code de départ : le modèle d'un boîtier avec ses esquisses, extrusions et poches, essayé sur des modèles faits par ses propres tests ; rien n'a été exécuté sur une machine et aucune exigence n'est validée.

**Ensuite**

* Faire lire et écrire le domaine mécanique du format de projet par l'outil de cartes, ouvrir le fichier STEP dans un logiciel de CAO, puis étendre les assemblages au-delà des contraintes le long d'un axe et comparer l'estimation des ailettes de refroidissement à une mesure, chacun avec ses tests.

## 🌍 Langues

Le README et les textes existent en anglais, espagnol, français, italien, allemand, chinois, japonais et portugais européen.

## 🔗 Projets liés

* [EH3D-DOCS](https://github.com/JuanenRac/EH3D-DOCS) : la carte de la suite, son architecture, les conventions et les contrôles partagés
* [EH3D-COMMON](https://github.com/JuanenRac/EH3D-COMMON) : l'identité d'objet (UUID v7) qu'utilisent les trous ; plus tard le conteneur de projet et le crate de diagnostic
* [EH3D-CORE-LIBS](https://github.com/JuanenRac/EH3D-CORE-LIBS) : la géométrie 2D dont le décalage compense le rayon d'un outil dans le dessin d'une esquisse
* Relations prévues, pas encore construites (EH3D-PHOENIX-PCB, EH3D-THERMAL-LAB) : voir [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md)

## 📚 Documentation

* [Les conventions de la suite](https://github.com/JuanenRac/EH3D-DOCS/blob/main/docs/CONVENTIONS.md)
* [Journal des modifications](CHANGELOG.md)
* [Périmètre, exigences, dépendances, modèle de menaces et décisions](docs/SCOPE.md)
* [La liaison avec le serveur EH3D : projets et rapports qui y sont conservés](docs/SERVER.md)
* [La carte et le boîtier dans un projet de la suite (`.eh3d`)](docs/BOARD_INTERCHANGE.md)

## 🤝 Contribuer et communauté

* Avant une pull request, exécutez `python -I tools/ci_validate.py` et les tests de la base : tout doit réussir. Voir [CONTRIBUTING.md](CONTRIBUTING.md) et le [code de conduite](CODE_OF_CONDUCT.md).
* Le README existe en huit langues : une modification du texte se fait dans les huit fichiers, et les deux images sont dessinées à partir de `docs/architecture.json` et `docs/structure.json` par `tools/make_architecture.py` et `tools/make_structure.py`.
* Signalez une vulnérabilité en privé : [SECURITY.md](SECURITY.md). Questions, idées et rapports : electrohobby3d@gmail.com ([SUPPORT.md](SUPPORT.md)).

## 👤 AUTEUR

**JuanenRac (Electro Hobby 3D)** · electrohobby3d@gmail.com

## 📜 LICENCE

Logiciel : GPL-3.0-or-later. Voir [LICENSE](LICENSE). Les conceptions matérielles de la suite utilisent la CERN OHL-S.
