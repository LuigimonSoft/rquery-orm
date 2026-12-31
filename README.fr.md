# rquery-orm

[English](README.md) | [Español](README.es.md) | [Français](README.fr.md) | [简体中文](README.zh-CN.md)

## Sommaire

- [SQLite](#sqlite)
- [PostgreSQL](#postgresql)
- [SQL Server](#sql-server)
- [Utilisation commune](#shared-usage)
- [Comment contribuer](#contributing)

ORM léger pour Rust avec constructeur de requêtes de style SQL, dérivation d’entités, mapping de lignes et dépôts asynchrones. Ce guide décrit le code de développement Unreleased, non un paquet publié. La sémantique varie selon le moteur.

## SQLite

### Connexion

```rust
use rquery_orm::{connect_sqlite, DatabaseRef};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let DatabaseRef::Sqlite(connection) =
        connect_sqlite("app.sqlite").await?
    else {
        unreachable!("connect_sqlite returns the SQLite backend");
    };
    connection.close().await?;
    Ok(())
}
```

Les connexions `":memory:"` indépendantes ont des bases distinctes ; les handles partagés désignent la même connexion. La fermeture asynchrone explicite invalide les handles partagés. Le busy timeout initial est de 2 000 ms par connexion, et non une échéance globale. Une opération dispatchée peut se terminer après annulation.

### Entités

```rust
use rquery_orm::Entity;

#[derive(Entity, Debug, Clone)]
#[table(name = "Employees", sqlite)]
struct Employee {
    #[key(name = "EmployeeId")]
    id: i32,
    #[column(name = "FirstName")]
    name: String,
}
```

Le mapping SQLite est opt-in. Le mapping nommé et préfixé est pris en charge ; les champs non-clés ignorés et les relations utilisent `Default`, sans chargement automatique des relations.

### Capacités et limites

SQLite prend en charge SELECT, les filtres liés, INNER/LEFT JOIN, LEFT JOIN avec côté droit optionnel, les dictionnaires à clé simple admissible, INSERT/UPDATE à clé explicite, la recherche et DELETE simples, ainsi que DELETE par entité composite admissible. La recherche composite exige tous les prédicats de clé dans le DSL. La recherche et DELETE scalaires composites sont rejetés. INSERT à clé entière générée utilise un terminal distinct. Le callback transactionnel expose uniquement INSERT dans sa portée, pas le CRUD complet. Aucune API publique de migrations versionnées n’est disponible ; les tests du prototype CREATE TABLE ne prouvent pas leur prise en charge. Voir le [guide SQLite](docs/sqlite.md) (en anglais).

## PostgreSQL

### Connexion

```rust
use rquery_orm::connect_postgres;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let db = connect_postgres(
        "localhost", 5432, "mydb", "postgres", "secret",
    ).await?;
    Ok(())
}
```

Identifiants locaux uniquement illustratifs. PostgreSQL utilise des paramètres positionnels et les API de dépôt serveur existantes. Voir les [tests d’intégration](tests/it_pg.rs).

## SQL Server

### Connexion

Utilisez `connect_mssql` ; consultez [l’implémentation de connexion](src/db.rs) et les [tests d’intégration](tests/it_mssql.rs) pour la signature et les exemples exécutables. SQL Server utilise ses propres marqueurs de paramètres. Les exemples de connexion ne constituent pas un guide TLS de production.

<a name="shared-usage"></a>

## Utilisation commune

### Installation

```toml
[dependencies]
rquery-orm = { path = "../rquery-orm" }
```

Adaptez le chemin local. Le manifeste de développement déclare ORM 0.1.0 et macro locale 1.1.0. Les trois pilotes sont inclus ; aucune feature Cargo indépendante ne sélectionne le moteur. SQLite utilise rusqlite 0.32.1 avec moteur embarqué. Des versions publiées identiques ne prouvent pas la disponibilité d’Unreleased. Les matches exhaustifs sur `DbKind` et `DatabaseRef` doivent traiter `Sqlite` ou un joker.

Pour un développement reproductible, utilisez le checkout exact de référence et conservez le Cargo.lock de l’ORM ; les applications clientes doivent conserver leur propre fichier de verrouillage. La macro correspondante est compilée depuis les sources incluses et doit précéder toute future publication de l’ORM. La référence de compatibilité est l’ORM 1.0.0 publié, et non la version du manifeste de développement. Les nouvelles variantes d’enum constituent une rupture de compatibilité pour les correspondances exhaustives ; une version 2.0.0 de l’ORM est proposée pour examen par le propriétaire, sans approbation ni annonce de publication.

### Déclarer une entité

```rust
use chrono::NaiveDateTime;
use rquery_orm::Entity;

#[derive(Entity, Debug, Clone)]
#[table(name = "Employees")]
pub struct Employees {
    #[key(is_identity = true)]
    pub employee_id: i32,
    #[column]
    pub first_name: String,
    #[column]
    pub last_name: String,
    #[column]
    pub age: i32,
    #[column]
    pub hire_date: NaiveDateTime,
}
```

Exemple historique de clé identity destiné aux serveurs. INSERT ordinaire SQLite exige des clés explicites non identity. Les fragments historiques suivants supposent des entités et champs définis par l’application, dont Countries et country_id ; ils ne forment pas une application autonome.

### Construire des requêtes

```rust
use rquery_orm::{col, on, condition, GenericRepository, JoinType, QueryExecutor};
let repo = GenericRepository::<Employees>::new(db);
let rows = repo.Select()
    .Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
    .Where(condition!(Employees::country_id == "Mex"))
    .OrderBy("Employees.HireDate DESC")
    .Top(10).to_list_async().await?;
```

### Join

```rust
use rquery_orm::{on, JoinType};
let rows = repo.Select()
    .Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
    .to_list_async().await?;
```

```rust
use rquery_orm::{col, JoinType};
let rows = repo.Select()
    .Join(JoinType::Left, "Countries C", col!("Employees.CountryId").eq(col!("C.CountryId")))
    .to_list_async().await?;
```

### Where

```rust
use rquery_orm::condition;
let rows = repo.Select().Where(condition!(Employees::country_id == "Mex"))
    .to_list_async().await?;
```

```rust
use rquery_orm::{on, condition, JoinType};
let rows = repo.Select()
    .Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
    .Where(condition!(Employees::country_id == Countries::country_id))
    .to_list_async().await?;
```

```rust
use rquery_orm::condition;
let rows = repo.Select().Where(condition!("E.CountryId" == "Mex"))
    .to_list_async().await?;
```

Le dernier fragment suppose l’alias E établi. Liez les valeurs non fiables ; les identifiants, alias et fragments OrderBy doivent être fiables. Les restrictions de dialecte s’appliquent. SQLite conserve Top(0) pour un résultat unique ; les serveurs le remplacent historiquement par Top(1).

### Insérer

```rust
use rquery_orm::Crud;
let employee = Employees {
    employee_id: 0,
    first_name: "Ann".into(),
    last_name: "Lee".into(),
    age: 30,
    hire_date: chrono::Utc::now().naive_utc(),
};
repo.insert_async(&employee).await?;
```

Cet exemple identity est destiné aux serveurs. Les clés entières générées SQLite exigent `insert_returning_id_async` et ses préconditions de schéma physique.

### Mettre à jour

```rust
let mut e = rows[0].clone();
e.last_name = "Updated".into();
repo.update_async(&e).await?;
```

Suppose un résultat non vide.

### Supprimer

```rust
use rquery_orm::val;
repo.delete_by_key_async(val!(e.employee_id)).await?;
```

Utilisez les terminaux scalaires uniquement pour les clés simples appropriées. PostgreSQL et SQL Server conservent la recherche et DELETE scalaires historiques sur la première clé des métadonnées composites ; ce n’est pas un comportement de clé composite complète. Utilisez des prédicats complets pour la recherche composite. L’unicité physique est requise ; les erreurs de nombre de lignes après écriture ne garantissent pas le rollback. Les triggers peuvent affecter d’autres lignes.

### Validations

```rust
use rquery_orm::{Entity, Validatable};
#[derive(Entity)]
#[table(name = "Users")]
pub struct User {
    #[key(is_identity = true)]
    pub id: i32,
    #[column(required, max_length = 30, error_required = "Username is required", error_max_length = "Max 30 chars")]
    pub username: String,
    #[column(regex = "^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\\.[a-zA-Z]{2,}$", error_regex = "Invalid email format")]
    pub email: String,
}
let user = User { id: 0, username: "".into(), email: "bad".into() };
if let Err(errors) = user.validate() {
    for e in errors { println!("{e}"); }
}
```

Activez la règle avec `#[column(not_blank)]` ou `#[column(not_blank = true, error_not_blank = "Name cannot be blank")]` sur les champs chaîne reconnus, y compris les chaînes optionnelles prises en charge. Les valeurs présentes pour lesquelles `trim().is_empty()` de Rust (espaces Unicode) est vrai sont rejetées sans modification. `None` suit les règles de présence existantes. Le message par défaut utilise le nom de colonne mappé suivi de ` cannot be blank` ; un message personnalisé exige que la règle soit activée. `not_blank = false` la désactive. Les contrôles existants de présence, de chaîne vide, de longueur et de regex restent inchangés ; le contrôle des blancs intervient après la regex.

Les bornes numériques facultatives prennent en charge les champs directs `i32`, `i64`, `Option<i32>` et `Option<i64>` (hors relations). Utilisez `#[column(greater_than_or_equal = 0, less_than = 100, error_less_than = "Value must be below 100")]` pour un intervalle. Les règles disponibles sont `greater_than`, `greater_than_or_equal`, `less_than` et `less_than_or_equal` ; utilisez au plus une borne inférieure et une borne supérieure. Les bornes sont des littéraux entiers décimaux non signés, sans suffixe ni séparateur, ou des chaînes décimales signées canoniques (p. ex. `"-10"`) ; une borne hors plage du type ou un intervalle sans entier représentable provoque une erreur de compilation. Chaque règle accepte son message de type chaîne préfixé par `error_`, uniquement lorsque la règle est déclarée. Le message par défaut utilise le nom de colonne mappé, la comparaison et la borne. Les valeurs présentes sont comparées sans modification ; `None` suit les règles de présence existantes. Aucune borne numérique n’est activée par défaut.

L’appartenance littérale facultative accepte uniquement les champs directs `String` ou `Option<String>` (hors relations, alias et types qualifiés). Par exemple, déclarez `#[column(one_of("Pending", "Paid"), error_one_of = "Invalid status")]` sur un champ de statut. La liste directe et non qualifiée `one_of` doit contenir de 1 à 64 littéraux de chaîne ordinaires ou bruts sans suffixe (une virgule finale est autorisée) ; chaque valeur décodée doit compter de 0 à 256 octets UTF-8 et les doublons décodés sont rejetés. Les valeurs présentes sont comparées par égalité exacte de chaînes, sans suppression des espaces, changement de casse, normalisation Unicode ni mutation. Les chaînes vides et les espaces sont des membres valides s’ils figurent dans la liste, mais ne dispensent pas des contrôles précédents de présence, chaîne vide, longueur, regex ou blancs. L’appartenance intervient en dernier, après `not_blank` ; `None` suit les règles de présence existantes et n’est pas comparé. Par défaut, une valeur absente de la liste produit le nom de colonne mappé suivi de ` is not an allowed value`. `error_one_of` est un littéral de chaîne facultatif sans suffixe (même vide), uniquement avec `one_of` ; chacun des deux éléments ne peut être déclaré qu’une fois. Aucune règle d’appartenance n’est activée par défaut.

L’appel direct `Validatable::validate()` conserve les messages originaux. INSERT et UPDATE ordinaires rejettent les entités invalides avant l’écriture du dépôt sur les trois moteurs. Unreleased renvoie `EntityValidationError::Rejected` avec Display fixe `Entity validation failed`, sans les messages originaux comme source. Cela ne redéfinit pas returning-id, INSERT transactionnel, DELETE, mapping ni les erreurs natives.

L’INSERT SQLite ordinaire à clé explicite distingue `SqliteInsertError::Busy` et `SqliteInsertError::ConstraintViolation` ; ces catégories ne prouvent pas une classification équivalente pour les autres terminaux. Consultez le [guide SQLite](docs/sqlite.md) pour les contrats distincts de validation et d’erreurs.

```rust
use rquery_orm::EntityValidationError;
if let Err(error) = repo.insert_async(&employee).await {
    if matches!(error.downcast_ref::<EntityValidationError>(), Some(EntityValidationError::Rejected)) {
        // Handle entity validation rejection.
    } else { return Err(error); }
}
```

### Dépôt dual et jointure typée

```rust
use rquery_orm::{on, GenericRepository, JoinType};
let pairs: Vec<(Employees, Countries)> =
    GenericRepository::<(Employees, Countries)>::new(db)
        .Select().Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
        .Top(10).to_list_async().await?;
```

C’est le terminal de paires obligatoires. Les API SQLite spécifiques de côté droit optionnel, dictionnaire, returning-id et callback transactionnel ne prouvent pas des API serveur équivalentes. Voir le [guide SQLite](docs/sqlite.md).

### Tests et compatibilité

Base `f6fa7b6edecd4e07d45ade47b9a496ed6b9e1c2b` : [CI #328](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982) a réussi 5/5 jobs, SQLite sous Linux/macOS/Windows, PostgreSQL 16 (10 tests), SQL Server 2022 (11 tests) et Sonar. Le succès des régressions existantes ne constitue pas une acceptation commune complète. Les nouveaux exemples documentaires n’ont pas été compilés. Voir [preuves](docs/sqlite.md#verification-evidence), [changelog](CHANGELOG.md), [exemples](examples/usage.rs) et [tests](tests/).

### Licence

MIT.

<a name="contributing"></a>

## Comment contribuer

Utilisez les [tickets](https://github.com/LuigimonSoft/rquery-orm/issues) et les [pull requests](https://github.com/LuigimonSoft/rquery-orm/pulls) du dépôt pour discuter et proposer des modifications. Consultez les [tests](tests/) existants et le [workflow CI](.github/workflows/ci.yml) lors de la préparation des modifications. Le workflow comprend SQLite sous Linux, macOS et Windows ainsi que des tests d’intégration avec des services PostgreSQL et SQL Server. Distinguez la couverture existante des tests réellement exécutés ; consultez les [preuves de vérification SQLite](docs/sqlite.md#verification-evidence).
