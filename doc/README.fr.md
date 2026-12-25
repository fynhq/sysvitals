<p align="center">
  <img src="../logo/sysvitals_logo_1024.png" alt="SysVitals logo" width="160" />
</p>

# SysVitals

SysVitals est un moniteur léger CPU / mémoire / réseau pour la barre des tâches Windows et la barre des menus de macOS. Il affiche les pourcentages et les débits en temps réel, suit la police, le DPI et l'apparence claire/sombre du système, et ouvre un graphique d'historique CPU / mémoire au clic.

La barre d'état est écrite en code natif léger et reste compacte : environ 10 Mo sous Windows 11, en version release avec les réglages par défaut. Elle fonctionne sous Windows 10 2004+ / 11 (x64, arm64) et macOS 14+ (Apple Silicon, Intel).

[English](../README.md) | [中文](README.zh.md) | [Русский](README.ru.md) | [Español](README.es.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | Français | [Português](README.pt.md) | [Deutsch](README.de.md) | [العربية](README.ar.md)

## Installation

**Windows** — téléchargez `SysVitals_Windows_<arch>_v<version>_setup.exe` depuis [Releases](https://github.com/fynhq/sysvitals/releases) et exécutez-le. L'installateur installe pour l'utilisateur courant dans `%LOCALAPPDATA%\Programs\SysVitals` et ne demande pas de droits administrateur. Le zip portable `..._portable.zip` se décompresse en un seul dossier `SysVitals/` contenant les deux exécutables ; lancez `SysVitals.exe` et gardez les deux fichiers ensemble. La compilation n'est pas signée : si SmartScreen apparaît, choisissez **Informations complémentaires → Exécuter quand même**.

**macOS** — téléchargez le dmg, glissez `SysVitals.app` dans `/Applications` (ou `~/Applications`) et lancez l'app, pas les binaires dans `Contents/MacOS`. La compilation est seulement signée ad-hoc, sans notarisation ; si macOS la bloque, retirez l'attribut de quarantaine :

```sh
xattr -d -r com.apple.quarantine /Applications/SysVitals.app
```

Utilisez le chemin réel si l'app est installée dans `~/Applications` ; ajoutez `sudo` en cas d'erreur de permissions. SysVitals vit dans la barre des menus sans icône dans le Dock (la fenêtre de réglages peut en afficher une pendant qu'elle est ouverte).

**Mise à niveau et désinstallation** — les réglages, l'historique et les journaux se trouvent dans `%APPDATA%\SysVitals` (Windows) et `~/Library/Application Support/SysVitals` (macOS), et sont conservés lors des mises à niveau. Il n'y a pas de mise à jour automatique : relancez le nouveau setup Windows par-dessus l'installation existante (ou remplacez le dossier portable), ou remplacez l'app macOS puis relancez la commande de quarantaine. Pour désinstaller, utilisez Paramètres → Applications sous Windows (ou supprimez le dossier portable) et placez l'app dans la corbeille sous macOS ; supprimez aussi le dossier de données pour effacer réglages, historique et journaux. Sous macOS, désactivez d'abord l'ouverture à la connexion.

## Utilisation

- Cliquez sur l'indicateur pour ouvrir le graphique d'historique CPU / mémoire ; recliquez, cliquez ailleurs ou appuyez sur Échap pour fermer. La fenêtre de réglages et le graphique se ferment aussi avec Ctrl+W / Ctrl+Q sous Windows et Cmd+W / Cmd+Q sous macOS.
- Clic droit pour le Gestionnaire des tâches (Windows) ou le Moniteur d'activité (macOS), les réglages, le redémarrage et quitter.
- Les réglages sont enregistrés immédiatement. La langue de l'interface suit le système au premier lancement (repli sur l'anglais) et se change dans les réglages. Configurez l'intervalle d'échantillonnage (1/2/3 s ; 2 s par défaut), la disposition, les préfixes, le thème de l'indicateur et l'ancrage/marge de la barre des tâches Windows ; les barres des tâches verticales sont prises en charge.
- Les réglages et l'historique suivent l'apparence et la couleur d'accentuation du système ; le thème de l'indicateur Windows peut être auto, clair ou sombre.
- L'ouverture à la connexion est désactivée par défaut ; sous macOS, la première activation peut nécessiter une approbation dans **Réglages Système → Général → Ouverture et extensions**.
- Les plages d'historique sont 5 minutes, 1 heure, 1 jour et 1 mois ; les données sont conservées jusqu'à un mois et les journaux de plus de 7 jours sont supprimés. Le bouton copier — ou Ctrl+C sous Windows / Cmd+C sous macOS — exporte la plage visible en TSV avec BOM UTF-8 ; les débits réseau sont affichés en temps réel uniquement. La rétention de l'historique est un réglage avancé de `config.toml` (`history.retention_days`), pas un contrôle de la fenêtre de réglages.
- Sous Windows, chaque barre des tâches visible a son propre indicateur ; activez « Afficher la barre des tâches sur tous les écrans » pour l'afficher sur les écrans secondaires.
- Toutes les données restent locales ; pas de télémétrie, de service cloud ni de compte.

## Compiler depuis les sources

Nécessite une toolchain Rust stable (MSVC sous Windows, outils en ligne de commande Xcode sous macOS). `cargo build` et `cargo test` couvrent le cœur multiplateforme :

```sh
cargo build
cargo test
cargo run -p sysvitals-core --example monitor
```

Les paquets officiels sont compilés par la CI. Pour compiler une crate de plateforme sur son OS natif :

```sh
cargo build -p app-win
cargo build -p app-mac
cargo build -p app-panel
```

## Licence

Distribué sous licence MIT. Voir [LICENSE](../LICENSE).
