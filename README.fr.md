![SysTrace — suivi des performances et de l’énergie sous Linux](assets/banner.svg)

[English](README.md) · [Installation](#installation) · [Usages](#usages) · [Raccourcis](#raccourcis) · [Mesures](#mesures) · [Guide technique](docs/engineering.md) · [Portfolio](https://galaup.tech)

[![GPL v3 uniquement](https://img.shields.io/badge/licence-GPL--3.0--only-54e4c5)](LICENSE)
[![Rust 2024](https://img.shields.io/badge/Rust-edition_2024-ff9963)](Cargo.toml)
[![Mesures Fedora](https://img.shields.io/badge/mesures-Fedora_45-92b8ff)](benchmarks/fedora.json)

# SysTrace

**Quel effet a eu le dernier réglage de votre bureau Linux ?** Repérez un pic CPU, identifiez l’application qui occupe la mémoire, puis enregistrez deux sessions comparables et ouvrez les résultats hors ligne. Un exécutable Rust lit les compteurs Linux à la demande. Aucun démon, compte ou système de télémétrie.

![Vue réelle dans un pseudo-terminal de 108 colonnes et 27 lignes](assets/overview.png)

`0.1.0-alpha.1` · Version locale x86-64 testée sous Fedora 45. La diffusion publique reste à effectuer. Un tiret indique une valeur indisponible ou en cours de calcul. La batterie était pleine et seule l’interface de bouclage était visible dans l’espace réseau de test.

<details><summary>Voir une session réelle du tableau de bord et d’Energy Lab</summary>

![Trames réelles du terminal](assets/session.gif)

Le script [capture.py](scripts/capture.py) restitue les trames émises par le programme dans un pseudo-terminal. Les mesures proviennent de la machine.
</details>

## Installation

Depuis le dépôt, avec Cargo et un éditeur de liens Linux, lancez

```sh
cargo install --locked --path .
```

Depuis le **dossier de distribution local**, examinez `install.sh` puis lancez la commande suivante. Le script contrôle le binaire et les licences avec `SHA256SUMS` et installe SysTrace dans `~/.local/bin`.

```sh
bash install.sh install
```

Le dossier `dist/` est généré localement et exclu de Git. Le binaire local nécessite x86-64, glibc ≥ 2.39 et libgcc. Vérifiez séparément la provenance de la liste des empreintes. Aucune publication sur crates.io n’est supposée. Le [guide d’installation](docs/install.md) couvre les mises à jour, la désinstallation, les complétions, RPM, DEB et Arch.

```sh
systrace doctor
systrace
systrace energy --theme nord
systrace --eco
systrace --json
```

## Usages

### Quelle mémoire Brave occupe-t-il réellement ?

```sh
systrace processes --group --search brave --once
systrace processes --tree
systrace processes --json
```

Consultez le total **PSS** lorsque la couverture est complète. Chaque page partagée compte au prorata. SysTrace regroupe les processus par UID et exécutable, reconnaît les auxiliaires de Brave et suit les descendants du même utilisateur. Si un processus est illisible, le total reste indisponible. Ce regroupement heuristique peut inclure une application indépendante lancée par le navigateur. La vue affiche également RSS, approximation de la mémoire partagée, CPU, état (`Z` pour zombie), propriétaire, threads, temps CPU cumulé, E/S et cgroups.

### La batterie explique-t-elle l’écart ?

![Energy Lab avec batterie pleine et domaines RAPL inaccessibles](assets/energy.png)

Consultez la puissance de décharge, les moyennes sur 30/60/300 s, l’énergie de session couverte, la santé et l’autonomie estimée. Examinez les états de repos du CPU0, la politique CPU, les états PCI et la couverture Intel RAPL. `systrace energy --json` inclut les variations d’interruptions et les compteurs de réveil liés à la suspension. La puissance RAPL concerne un seul boîtier processeur. SysTrace n’attribue jamais de watts mesurés à un processus.

### Comparer deux réglages de HyprKILL ou d’un autre bureau

```sh
systrace benchmark --duration 300 --name before
# Modifier un réglage, reproduire la même charge et attendre sa stabilisation.
systrace benchmark --duration 300 --name after
systrace compare before after
systrace report before after --anonymous -o comparison.html
```

Enregistrez RAM, CPU, batterie, puissance du processeur, température, E/S des disques physiques, réseau, interruptions et entrées au repos du CPU0. Ouvrez [l’exemple HTML](examples/comparison.html) en local pour consulter deux sessions de 15 secondes sur **la même configuration**. Vérifiez les durées couvertes avant de comparer les wattheures. [Protocole reproductible](docs/measurements.md)

### Examiner un démarrage, le réseau ou un inventaire

```sh
systrace audit
systrace boot
systrace snapshot save baseline
# Redémarrer ou modifier un réglage.
systrace snapshot save optimized
systrace snapshot diff baseline optimized
systrace network --once
systrace network --ping 127.0.0.1
```

- **Tableau de bord** — CPU, fréquences, température, charge, durée de fonctionnement, RAM, cache, swap, pression mémoire PSI, compteurs GPU disponibles, E/S et énergie.
- **Audit** — services système, démarrage automatique XDG, swap, zram, pression mémoire et réglages. Les [règles](docs/audit.md) documentent la confiance, les risques et les vérifications.
- **Démarrage** — temps systemd, chemin critique et jusqu’à 20 entrées de `blame`. Les instantanés détaillés permettent de comparer plusieurs démarrages.
- **Réseau** — IP, sockets et statistiques TCP/UDP, DNS, routes IPv4, erreurs et pertes. Seul `--ping` demande un échange réseau.
- **Sans interface** — `--once`, une redirection ou `TERM=dumb` produisent une mesure. Utilisez `--json` pour un document unique et `--help` avec chaque commande.

## Raccourcis

| Touche | Effet |
|---|---|
| `1` `2` `3` `4` / Tab | Vue générale, processus, énergie, réseau |
| ↑ ↓ / `j` | Défiler ou déplacer la sélection, `j` descend |
| `/` · Entrée · Échap | Filtrer, valider, effacer |
| `s` · `t` · `g` | Trier par CPU/RSS/PSS/écritures, arborescence, groupes |
| `k` puis `y` | Confirmer SIGTERM pour le PID sélectionné. Une autre touche annule |
| Espace · `?` · `q` | Pause, aide, quitter |

Utilisez un terminal UTF-8, idéalement de 100×26 ou plus. Les fenêtres étroites tronquent les colonnes et passent en mode compact sous 46×10. Choisissez `midnight` pour le turquoise, `monochrome` pour le texte uni, `nord` pour le bleu glacier, `catppuccin` pour le lilas, `oled` pour le cyan, `matrix` pour le vert ou `cern` pour le bleu et or. Ces palettes sont indépendantes, sans affiliation. `NO_COLOR` et `--no-color` coupent la couleur. Personnalisez l’accent et l’alerte RAM dans [config.json](examples/config.json).

## Mesures

![Coûts CPU et mémoire mesurés dans un pseudo-terminal](assets/cost.svg)

Fedora 45, x86-64, i5-12450HX, pseudo-terminal isolé, 30 s par vue. Le tableau de bord a utilisé **3,22 Mio de RSS** et **0,1099 % d’un cœur**. Délai médian avant la première trame complète de **2,215 ms** sur 15 démarrages. Exécutable de **1 165 000 octets**. Les mesures incluent le lancement dans un espace de processus restreint. Le coût électrique attribuable au moniteur reste inconnu. [Résultats bruts](benchmarks/fedora.json) · [Méthode et limites](docs/measurements.md)

| Environnement | Validation |
|---|---|
| Fedora 45 x86-64 | Compilation locale, terminal, CLI, installation utilisateur, extraction des paquets et mesures |
| Debian, Ubuntu, Arch x86-64 | Vérification prévue dans la CI, aucune validation locale de ces distributions |
| ARM64 | Prévu, aucun binaire |
| Intel Arc sur la machine de test | État DRM accessible, activité et VRAM indisponibles |
| systemd et RAPL | Accès restreint sur la machine de test. Gestion des données manquantes vérifiée |

## Architecture

```mermaid
flowchart LR
  K["procfs · sysfs"] --> S["Collecte + horloge monotone"]
  S --> T["Terminal · historique borné"]
  S --> J["CLI · JSON"]
  S --> B["Sessions enregistrées"]
  B --> H["HTML + SVG intégré"]
  D["systemd · XDG"] --> A["Audit + instantanés"]
  A --> J
```

[Sources, unités, extensions et erreurs](docs/engineering.md) · [Logo ASCII](assets/logo.txt) · [Logo SVG](assets/logo.svg)

## Sécurité et confidentialité

Aucune télémétrie ni modification automatique des réglages. Le suivi en direct ne crée aucun enregistrement. Les inventaires détaillés peuvent contenir des noms, des unités et des paramètres. Les commandes `snapshot save NOM --anonymous` et `report SESSION --anonymous` limitent l’export aux agrégats. Relisez le fichier avant partage. [Sécurité](SECURITY.md)

## FAQ

**Pourquoi les watts manquent-ils sur secteur ?** Une batterie pleine ou en charge ne mesure pas la consommation à la prise. RAPL couvre d’autres composants et peut nécessiter des droits supplémentaires.

**Pourquoi la première valeur CPU est-elle vide ?** Le calcul nécessite deux lectures successives. L’interface apparaît immédiatement. Le mode ponctuel attend environ 250 ms.

**Puis-je utiliser SysTrace en conteneur ?** Oui. Certains compteurs restent globaux tandis que les espaces de noms des processus et du réseau peuvent masquer une grande partie de l’activité.

**Cette version est-elle prête pour la production ?** L’alpha demande encore des validations avec systemd accessible, une batterie en décharge, plusieurs pilotes et distributions. La relecture interactive, la souris et les paquets signés restent à développer.

## Projet

Les prochaines étapes couvrent les capteurs, la comparaison des démarrages, la distribution signée et ARM64. Consultez la [feuille de route](ROADMAP.md), le [journal des versions](CHANGELOG.md), le [guide de contribution](CONTRIBUTING.md) et le [code de conduite](CODE_OF_CONDUCT.md).

Créé par [rafael12g](https://galaup.tech) · [GPL-3.0-only](LICENSE) · [Licences des dépendances](THIRD_PARTY.txt)
