# rquery-orm

[English](README.md) | [Español](README.es.md) | [Français](README.fr.md) | [简体中文](README.zh-CN.md)

## Sommaire

- [SQLite](#sqlite)
- [PostgreSQL](#postgresql)
- [SQL Server](#sql-server)
- [Utilisation commune](#shared-usage)
- [Règles de validation et exemples](#validation-rules)
- [Projection DTO typée](#typed-projection)
- [Count et Any](#count-any)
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
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
anyhow = "1"
chrono = { version = "0.4", features = ["clock"] }
regex = "1"
tiberius = { version = "0.12.3", default-features = false, features = ["native-tls", "tds73", "chrono", "rust_decimal"] }
tokio-postgres = { version = "0.7", features = ["with-uuid-1", "with-chrono-0_4", "with-serde_json-1"] }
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

### Tri typé (requêtes sur une seule entité)

Ces exemples supposent que la table Employees mappée contient les colonnes indiquées et qu’une connexion adaptée au moteur choisi est disponible. Le premier utilise un champ individuel sans macro et ajoute l’identifiant unique de l’employé comme critère explicite de départage. Le mapping SQLite reste optionnel.

```rust
use chrono::NaiveDateTime;
use rquery_orm::{DatabaseRef, Entity, GenericRepository, QueryExecutor};
use rquery_orm::query::OrderColumns;

#[derive(Entity, Debug)]
#[table(name = "Employees", sqlite)]
struct Employee {
    #[key(name = "EmployeeId")]
    employee_id: i32,
    #[column(name = "CountryId")]
    country_id: String,
    #[column(name = "HireDate")]
    hire_date: NaiveDateTime,
}

async fn latest_employees(db: DatabaseRef) -> anyhow::Result<Vec<Employee>> {
    let repo = GenericRepository::<Employee>::new(db);
    repo.Select()
        .OrderByDesc(Employee::columns().hire_date)?
        .ThenByAsc(Employee::columns().employee_id)?
        .Top(10)
        .to_list_async().await
}
```

Dans le second exemple, le groupe est ascendant dans l’ordre fourni par l’appelant : le pays d’abord, puis l’identifiant de l’employé. Réutilisez le type Employee ci-dessus.

```rust
use rquery_orm::{order_columns, DatabaseRef, GenericRepository, QueryExecutor};

async fn employees_by_country(db: DatabaseRef) -> anyhow::Result<Vec<Employee>> {
    let repo = GenericRepository::<Employee>::new(db);
    repo.Select()
        .OrderByAsc(order_columns!(Employee, country_id, employee_id))?
        .to_list_async().await
}
```

Dans `Query<T>`, `OrderByAsc` et `OrderByDesc` remplacent le tri précédent ; `ThenByAsc` et `ThenByDesc` ajoutent des critères à un tri primaire typé existant. Un groupe a une seule direction, conserve l’ordre des champs et ne peut pas être vide. Les champs doivent appartenir à la même entité de base canonique ; les colonnes mappées inconnues, ignorées, ambiguës, non prises en charge ou en double sont rejetées. Ces méthodes consomment le constructeur de requête et renvoient un `Result` ; propagez les erreurs avec `?`. Le `OrderBy(&str)` existant et les constantes de colonnes de type chaîne générées restent disponibles, inchangés et non dépréciés. Le tri textuel remplace le tri typé ; ce contrat initial ne couvre ni les sources jointes ou aliasées, ni `DualQuery`, les expressions arbitraires, l’ordre des NULL ou l’équivalence des collations.

La [CI #435 après fusion](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53265836886), sur le code de développement, a vérifié neuf séquences exactes d’identifiants retournés par exécution avec un jeu de données local de cinq lignes dont les identifiants, groupes et rangs sont des entiers non nuls : SQLite sur Linux, macOS et Windows, ainsi que PostgreSQL et SQL Server dans la CI Linux (45 assertions sur cinq exécutions). Elles couvrent le tri individuel et groupé ascendant et descendant, les directions mixtes avec départage explicite, Top(2) filtré, Top(4), Top(0) et le remplacement par un tri textuel. Ce jeu de données ne démontre pas le comportement du tri des dates, des collations de chaînes ou des NULL. Les exemples du README n’ont pas été compilés indépendamment dans une application consommatrice autonome.

<a name="typed-projection"></a>

### Projection DTO typée (requêtes sur une seule entité)

Utilisez `#[derive(Projection)]` pour sélectionner uniquement les champs demandés dans un DTO possédant ses valeurs. Cet exemple indépendant suppose une table Employees avec les colonnes mappées et types indiqués (dont Nickname nullable) et une connexion existante adaptée. Le mappage SQLite reste optatif sur l’entité de base. Le filtre SQL et le tri typé sont configurés avant la transition consommatrice `Select::<EmployeeSummary>()?`.

```rust
use rquery_orm::{condition, DatabaseRef, Entity, GenericRepository, Projection, QueryExecutor};
use rquery_orm::query::OrderColumns;

#[derive(Entity, Debug)]
#[table(name = "Employees", sqlite)]
struct DirectoryEmployee {
    #[key(name = "EmployeeId")]
    id: i32,
    #[column(name = "FirstName")]
    first_name: String,
    #[column(name = "CountryId")]
    country_id: String,
    #[column(name = "Nickname", allow_null)]
    nickname: Option<String>,
}

#[derive(Projection, Debug)]
#[projection(entity = DirectoryEmployee)]
struct EmployeeSummary {
    id: i32,
    #[projection(source = first_name)]
    display_name: String,
    nickname: Option<String>,
}

async fn employee_summaries(db: DatabaseRef) -> anyhow::Result<Vec<EmployeeSummary>> {
    let repo = GenericRepository::<DirectoryEmployee>::new(db);
    Ok(repo.Select()
        .Where(condition!(DirectoryEmployee::country_id == "Mex"))
        .OrderByAsc(DirectoryEmployee::columns().id)?
        .Top(10)
        .Select::<EmployeeSummary>()?
        .to_list_async().await?)
}
```

Le nom du champ DTO peut différer de celui de l’entité : `#[projection(source = first_name)]` désigne le champ Rust, non la colonne de la base. Les champs sélectionnés doivent être distincts, directement accessibles, issus de la même entité de base et de même type sémantique (i32, i64, bool ou String directs et leurs formes Option). Les alias de ces mêmes types sont admis ; coercitions, expressions arbitraires, champs calculés, relations et types non pris en charge tels que dates ou Decimal ne le sont pas. L’ordre de déclaration du DTO est conservé via des alias de résultat internes. Les champs non sélectionnés ne sont pas matérialisés.

Réutilisez les types et imports ci-dessus. Une requête projetée propose la génération SQL vérifiée ainsi que les terminaux liste et ligne unique. Ce dernier renvoie au plus une ligne (Top(5) est donc limité à un) ; le tri explicite par identifiant unique rend l’exemple déterministe. `try_to_sql()` retourne SQL et paramètres pour inspection sans exécuter la requête.

```rust
async fn first_summary(db: DatabaseRef) -> anyhow::Result<Option<EmployeeSummary>> {
    let repo = GenericRepository::<DirectoryEmployee>::new(db);
    let projected = repo.Select()
        .Where(condition!(DirectoryEmployee::country_id == "Mex"))
        .OrderByAsc(DirectoryEmployee::columns().id)?
        .Top(5)
        .Select::<EmployeeSummary>()?;
    let (_sql, _params) = projected.try_to_sql()?;
    Ok(projected.to_single_async().await?)
}
```

Le contrat initial est limité à une table de base canonique ; jointures, tri brut, sources avec alias, DualQuery, regroupements et expressions de projection arbitraires ne sont pas pris en charge. `ProjectionError` (dans `rquery_orm::query`) distingue les plans invalides et les résultats mal formés, notamment alias manquants ou dupliqués, NULL obligatoire, type natif incompatible ou échec de lecture. Une valeur optionnelle sélectionnée conserve None. Les lectures DTO sur SQL Server utilisent l’API de conversion native ; les tests actuels n’établissent pas l’équivalence des métadonnées pour des valeurs NULL de types différents. Top négatif est rejeté ; Top(0) renvoie une liste vide ou None après validation du plan, du moteur configuré et de l’activation SQLite, sans E/S (pas de vérification de connexion active). Les terminaux d’entité existants restent inchangés.

<a name="count-any"></a>

### Count et Any (requêtes sur une seule entité)

Utilisez `CountAsync()` pour le nombre de lignes correspondantes (i64), y compris celles dont des colonnes non sélectionnées sont NULL, et `AnyAsync()` pour l’existence (bool). Réutilisez DirectoryEmployee et les imports du dépôt ci-dessus. Chaque terminal consomme un nouveau Query et retourne une erreur typée `AggregateError` en cas d’échec ; aucune entité ni aucun DTO n’est matérialisé.

```rust
async fn employee_cardinality(db: DatabaseRef) -> anyhow::Result<(i64, i64, bool)> {
    let repo = GenericRepository::<DirectoryEmployee>::new(db);
    let count: i64 = repo.Select()
        .Where(condition!(DirectoryEmployee::country_id == "Mex"))
        .CountAsync().await?;
    let capped: i64 = repo.Select()
        .Where(condition!(DirectoryEmployee::country_id == "Mex"))
        .Top(10)
        .CountAsync().await?;
    let any: bool = repo.Select()
        .Where(condition!(DirectoryEmployee::country_id == "Mex"))
        .AnyAsync().await?;
    Ok((count, capped, any))
}
```

Count utilise COUNT_BIG(*) natif sur SQL Server et COUNT(*) sur PostgreSQL/SQLite. Un Top positif plafonne Count, mais ne modifie pas Any (EXISTS natif). Top(0) renvoie 0 ou false après validation du plan, du moteur configuré et de l’activation du mappage SQLite, sans vérifier une connexion active. Top négatif est rejeté. Les paramètres de filtrage existants sont conservés ; le tri typé valide est sans effet sur la cardinalité. Le tri brut, les jointures et les noms de table non canoniques sont rejetés. Le résultat doit contenir exactement une ligne/colonne scalaire native non nulle, de type natif correct, et un compte non négatif. Ces terminaux appartiennent à Query<T>, non à ProjectedQuery ou DualQuery ; regroupement, distinct, somme, moyenne et sémantique d’agrégation plus large restent hors contrat initial.

[CI #446 de la PR intégrée DTO/Count/Any](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53341793483) a réussi les cinq jobs dont Sonar : le job général Linux dédié a vérifié 1 cas historique DTO, 14 tests de comportement et 22 cas isolés de compilation, les fixtures locales PostgreSQL/SQL Server et contrats scalaires natifs existants, ainsi que les jobs de régression SQLite sous Linux, macOS et Windows (dont Count/Any). Ces tests sont limités au dépôt ; ils ne démontrent ni la compilation autonome de ces exemples README, ni la parité DTO multiplateforme, entre moteurs ou de performance.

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

<a name="validation-rules"></a>

### Validations

Ces exemples indépendants illustrent la validation directe sans base de données. Utilisez le code de développement local ; ils reposent sur le code source, mais n’ont pas été compilés comme programmes consommateurs autonomes. Le code généré par la macro se réfère à `tiberius::Row`, `tokio_postgres::Row` et, pour les expressions régulières, `regex::Regex` ; déclarez les dépendances directes compatibles indiquées dans le [guide SQLite](docs/sqlite.md#status-and-installation) ainsi que `regex = "1"` pour l’exemple de regex.

#### Présence, longueur et expressions régulières

`required` rejette les chaînes vides et les valeurs optionnelles absentes. `allow_null` vaut false par défaut pour les champs `Option`, tandis que `allow_empty` vaut true par défaut pour les chaînes. `required` est prioritaire. `min_length` et `max_length` comptent les octets UTF-8 (Rust `str::len`), non les caractères ni les graphèmes : `"é"` occupe 2 octets, `"你"` en occupe 3. Utilisez `error_required`, `error_allow_null`, `error_allow_empty`, `error_min_length`, `error_max_length` et `error_regex` pour choisir les messages. Les messages par défaut utilisent le nom de colonne mappé. La regex utilise la correspondance Rust ; employez des ancres pour valider la chaîne entière et un motif valide (un motif invalide peut provoquer un panic lors de son initialisation pendant la validation). Le champ n’est pas modifié.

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
fn main() {
    let user = User { id: 0, username: "".into(), email: "bad".into() };
    if let Err(errors) = user.validate() {
        for e in errors { println!("{e}"); }
    }
}
```

#### Chaînes non blanches et optionnelles

Activez la règle avec `#[column(not_blank)]` ou `#[column(not_blank = true, error_not_blank = "Name cannot be blank")]` sur les champs chaîne reconnus, y compris les chaînes optionnelles prises en charge. Les valeurs présentes pour lesquelles `trim().is_empty()` de Rust (espaces Unicode) est vrai sont rejetées sans modification. `None` suit les règles de présence existantes. Le message par défaut utilise le nom de colonne mappé suivi de ` cannot be blank` ; un message personnalisé exige que la règle soit activée. `not_blank = false` la désactive. Les contrôles existants de présence, de chaîne vide, de longueur et de regex restent inchangés ; le contrôle des blancs intervient après la regex.

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Profiles")]
struct Profile {
    #[key(is_identity = true)]
    id: i32,
    #[column(required, not_blank, min_length = 2, max_length = 40,
             error_not_blank = "Enter a display name")]
    name: String,
    #[column(allow_null = true, allow_empty = false)]
    nickname: Option<String>,
}

fn main() {
    let mut p = Profile { id: 1, name: "  ".into(), nickname: None };
    assert_eq!(p.validate().unwrap_err(), vec!["Enter a display name".to_string()]);
    p.name = "Ada".into();
    assert!(p.validate().is_ok());
    p.nickname = Some("".into());
    assert_eq!(p.validate().unwrap_err(), vec!["nickname cannot be empty".to_string()]);
}
```

#### Bornes d’entiers signés

Les bornes numériques facultatives prennent en charge les champs directs `i32`, `i64`, `Option<i32>` et `Option<i64>` (hors relations). Utilisez `#[column(greater_than_or_equal = 0, less_than = 100, error_less_than = "Value must be below 100")]` pour un intervalle. Les règles disponibles sont `greater_than`, `greater_than_or_equal`, `less_than` et `less_than_or_equal` ; utilisez au plus une borne inférieure et une borne supérieure. Les bornes sont des littéraux entiers décimaux non signés, sans suffixe ni séparateur, ou des chaînes décimales signées canoniques (p. ex. `"-10"`) ; une borne hors plage du type ou un intervalle sans entier représentable provoque une erreur de compilation. Chaque règle accepte son message de type chaîne préfixé par `error_`, uniquement lorsque la règle est déclarée. Le message par défaut utilise le nom de colonne mappé, la comparaison et la borne. Les valeurs présentes sont comparées sans modification ; `None` suit les règles de présence existantes. Aucune borne numérique n’est activée par défaut.

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Limits")]
struct Limits {
    #[key(is_identity = true)]
    id: i32,
    #[column(greater_than_or_equal = "-10", less_than = 100)]
    score: i32,
    #[column(allow_null = true, greater_than = 0, less_than_or_equal = 5000)]
    quota: Option<i64>,
}

fn main() {
    let mut v = Limits { id: 1, score: -10, quota: None };
    assert!(v.validate().is_ok());
    v.score = 100;
    v.quota = Some(0);
    assert_eq!(v.validate().unwrap_err(), vec![
        "score must be less than 100".to_string(),
        "quota must be greater than 0".to_string(),
    ]);
}
```

#### Valeurs littérales autorisées

L’appartenance littérale facultative accepte uniquement les champs directs `String` ou `Option<String>` (hors relations, alias et types qualifiés). Par exemple, déclarez `#[column(one_of("Pending", "Paid"), error_one_of = "Invalid status")]` sur un champ de statut. La liste directe et non qualifiée `one_of` doit contenir de 1 à 64 littéraux de chaîne ordinaires ou bruts sans suffixe (une virgule finale est autorisée) ; chaque valeur décodée doit compter de 0 à 256 octets UTF-8 et les doublons décodés sont rejetés. Les valeurs présentes sont comparées par égalité exacte de chaînes, sans suppression des espaces, changement de casse, normalisation Unicode ni mutation. Les chaînes vides et les espaces sont des membres valides s’ils figurent dans la liste, mais ne dispensent pas des contrôles précédents de présence, chaîne vide, longueur, regex ou blancs. L’appartenance intervient après `not_blank` et avant les trois prédicats de chaîne ; `None` suit les règles de présence existantes et n’est pas comparé. Par défaut, une valeur absente de la liste produit le nom de colonne mappé suivi de ` is not an allowed value`. `error_one_of` est un littéral de chaîne facultatif sans suffixe (même vide), uniquement avec `one_of` ; chacun des deux éléments ne peut être déclaré qu’une fois. Aucune règle d’appartenance n’est activée par défaut.

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Orders")]
struct Order {
    #[key(is_identity = true)]
    id: i32,
    #[column(not_blank, one_of("Pending", "Paid"), error_one_of = "Invalid status")]
    status: String,
}

fn main() {
    let mut order = Order { id: 1, status: "Pending".into() };
    assert!(order.validate().is_ok());
    order.status = "pending".into();
    assert_eq!(order.validate().unwrap_err(), vec!["Invalid status".to_string()]);
}
```

#### Préfixe, suffixe et sous-chaîne

Utilisez `starts_with = "prefix"`, `ends_with = "suffix"` et `contains = "substring"` uniquement sur les champs directs `String`/`Option<String>` (hors relations, alias et types qualifiés). Chaque règle accepte un littéral de chaîne sans suffixe, de 0 à 256 octets UTF-8 décodés ; elle peut apparaître une fois. `error_starts_with`, `error_ends_with` et `error_contains` sont des messages de chaîne facultatifs sans suffixe, uniquement avec la règle correspondante. Un motif vide correspond à toute chaîne présente ; les comparaisons distinguent la casse et ne suppriment pas les espaces, ne normalisent pas Unicode et ne modifient pas la valeur. Les messages par défaut ajoutent ` has invalid prefix`, ` has invalid suffix` ou ` is missing required substring` au nom de colonne mappé. Les valeurs optionnelles absentes ne sont pas comparées.

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Documents")]
struct Document {
    #[key(is_identity = true)]
    id: i32,
    #[column(starts_with = "INV-", ends_with = ".pdf", contains = "-2027-",
             error_ends_with = "Expected a PDF filename")]
    reference: String,
}

fn main() {
    let mut doc = Document { id: 1, reference: "INV-2027-001.pdf".into() };
    assert!(doc.validate().is_ok());
    doc.reference = "draft.txt".into();
    assert_eq!(doc.validate().unwrap_err(), vec![
        "reference has invalid prefix".to_string(),
        "Expected a PDF filename".to_string(),
        "reference is missing required substring".to_string(),
    ]);
}
```

#### Présence conditionnelle

Utilisez `required_when = "is_company"` sur les champs directs `String` ou `Option<String>` ; le déclencheur doit être un autre champ ordinaire direct `bool` de la même structure, désigné par son nom de champ Rust (pas son nom de colonne mappé). Les identifiants Unicode ordinaires sont acceptés ; les alias, types cibles qualifiés, relations, noms de déclencheur raw ou qualifiés et déclencheurs `Option<bool>` ne sont pas pris en charge. Si vrai, la règle rejette une chaîne vide ou `None` ; si faux, toutes les règles historiques s’appliquent encore, y compris `allow_null = false` par défaut. `required` inconditionnel est prioritaire ; la présence conditionnelle prime sur l’erreur historique null/vide. Elle ne rejette pas seule les espaces ; utilisez `not_blank`. Le message par défaut est le nom de colonne mappé suivi de ` is required` ; `error_required_when` est un littéral de chaîne facultatif sans suffixe, uniquement avec cette règle. Chaque élément peut apparaître une fois par champ.

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Customers")]
struct Customer {
    #[key(is_identity = true)]
    id: i32,
    is_company: bool,
    #[column(allow_null = true, required_when = "is_company",
             error_required_when = "Tax number required")]
    tax_number: Option<String>,
}

fn main() {
    let mut customer = Customer { id: 1, is_company: false, tax_number: None };
    assert!(customer.validate().is_ok());
    customer.is_company = true;
    assert_eq!(customer.validate().unwrap_err(), vec!["Tax number required".to_string()]);
    customer.tax_number = Some("".into());
    assert_eq!(customer.validate().unwrap_err(), vec!["Tax number required".to_string()]);
    customer.tax_number = Some("TAX-123".into());
    assert!(customer.validate().is_ok());
}
```

#### Validateurs personnalisés synchrones nommés

Utilisez `custom = "function_name"` sur les champs ordinaires directs `String`, `i32`, `i64`, `bool` ou leurs formes directes `Option`. Un pointeur de fonction synchrone sûre compatible est requis : `fn(&str) -> bool` pour les chaînes (y compris optionnelles), ou `fn(&i32) -> bool`, `fn(&i64) -> bool`, `fn(&bool) -> bool` pour les types respectifs. Chaque valeur présente invoque son callback une fois, après tous les contrôles existants du champ, même si elle est vide ou si un autre contrôle a échoué. Les valeurs optionnelles absentes ne l’invoquent jamais, même si elles sont obligatoires ou conditionnellement obligatoires. `true` n’ajoute aucune erreur ; `false` ajoute un message avec le nom de colonne mappé suivi de ` fails custom validation`, ou le littéral facultatif sans suffixe `error_custom`. Chaque élément peut apparaître une fois ; le message exige la règle.

Choisissez un chemin nommé ordinaire (local, module, `crate::`, `self::`, `super::`, identifiants Unicode compris), non une expression d’appel ou de fermeture, un identifiant raw, des espaces, un trait qualifié ou une syntaxe générique/turbofish explicite. Le typage sûr compatible rejette les signatures async et unsafe et les types d’argument/retour incompatibles, mais ne prouve pas la pureté ni n’exclut toute fonction générique compatible inférée ou constante de pointeur nommée. Les callbacks doivent être déterministes, bornés, sans panique ni E/S ; la macro n’intercepte pas les paniques et n’impose pas la pureté. Relations, alias et types de champ qualifiés ne sont pas pris en charge. Réutilisez des règles applicatives simples, non des contraintes de base de données ni des contrôles dépendant d’un état externe.

```rust
use rquery_orm::{Entity, Validatable};

mod validators {
    pub fn internal_code(value: &str) -> bool {
        value.starts_with("CODE-") && value.len() == 8
    }
}

#[derive(Entity)]
#[table(name = "Customers")]
struct Customer {
    #[key(is_identity = true)]
    id: i32,
    is_company: bool,
    #[column(allow_null = true, required_when = "is_company",
             custom = "crate::validators::internal_code",
             error_custom = "Invalid internal code")]
    code: Option<String>,
}

fn main() {
    let mut customer = Customer { id: 1, is_company: false, code: None };
    assert!(customer.validate().is_ok());
    customer.is_company = true;
    assert_eq!(customer.validate().unwrap_err(), vec!["code is required".to_string()]);
    customer.code = Some("".into());
    assert_eq!(customer.validate().unwrap_err(), vec![
        "code is required".to_string(),
        "Invalid internal code".to_string(),
    ]);
    customer.code = Some("CODE-123".into());
    assert!(customer.validate().is_ok());
}
```

#### Callbacks numériques et booléens

La même règle prend en charge les entiers signés et les booléens, y compris leurs formes optionnelles directes. Préférez les bornes intégrées pour les comparaisons ordinaires ; réservez les callbacks aux contrôles applicatifs réutilisables.

```rust
use rquery_orm::{Entity, Validatable};

fn even(value: &i32) -> bool { *value % 2 == 0 }
fn multiple_of_ten(value: &i64) -> bool { *value % 10 == 0 }
fn confirmed(value: &bool) -> bool { *value }

#[derive(Entity)]
#[table(name = "Limits")]
struct Limits {
    #[key(is_identity = true)]
    id: i32,
    #[column(greater_than = 0, custom = "even")]
    quantity: i32,
    #[column(allow_null = true, custom = "multiple_of_ten")]
    quota: Option<i64>,
    #[column(custom = "confirmed", error_custom = "Confirmation required")]
    accepted: bool,
}

fn main() {
    let mut limits = Limits { id: 1, quantity: 2, quota: None, accepted: true };
    assert!(limits.validate().is_ok());
    limits.quantity = -1;
    limits.quota = Some(11);
    limits.accepted = false;
    assert_eq!(limits.validate().unwrap_err(), vec![
        "quantity must be greater than 0".to_string(),
        "quantity fails custom validation".to_string(),
        "quota fails custom validation".to_string(),
        "Confirmation required".to_string(),
    ]);
}
```

#### Comparaisons de champs de la même structure

Utilisez `greater_than_field`, `greater_than_or_equal_field`, `less_than_field`, `less_than_or_equal_field` pour les comparaisons ordonnées de champs directs `i32` ou `i64` et leurs formes directes `Option`. `equal_to_field` et `not_equal_to_field` acceptent aussi les champs directs `String` et `bool` et leurs formes directes `Option`. Les deux champs doivent avoir le même type interne pris en charge ; les opérandes direct/direct, direct/optionnel, optionnel/direct et optionnel/optionnel sont permis. Aucune conversion. Chaque règle compare uniquement les deux valeurs présentes. Si l’une est `None`, la comparaison est ignorée ; les contrôles de présence existants (dont `required`, `required_when` et `allow_null`) s’appliquent indépendamment. Les chaînes vides présentes participent ; les chaînes sont comparées exactement, sans rognage, changement de casse, normalisation Unicode ni mutation.

Chaque comparaison référence un autre champ ordinaire non relationnel de la même structure par son nom Rust exact, non son nom de colonne mappé. Les références vers l’avant ou l’arrière et les identifiants Unicode ordinaires sont pris en charge. Les identifiants raw, chemins qualifiés, espaces, références à soi-même ou inconnues, alias nommés différemment et types qualifiés sont rejetés ; la macro reconnaît les graphies syntaxiques prises en charge et ne peut pas prouver la résolution sémantique du nom ni rejeter tous les noms de types masqués. Chaque opérateur et son littéral de chaîne facultatif sans suffixe `error_<operator>_field` correspondant (par exemple `error_equal_to_field`) peuvent apparaître une fois ; le message exige la règle. Les règles distinctes sont indépendantes, même contradictoires ou réciproques, sans récursion de dépendances. Les messages par défaut contiennent le nom de colonne gauche mappé, la phrase de comparaison et le nom exact du champ Rust droit, jamais les valeurs des champs. Le message explicite remplace le défaut.

##### Comparaisons ordonnées de champs

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Limits")]
struct Limits {
    #[key(is_identity = true)]
    id: i32,
    minimum: i32,
    #[column(allow_null = true)]
    maximum: Option<i32>,
    #[column(greater_than_field = "minimum", less_than_or_equal_field = "maximum")]
    value: i32,
    strict_max: i32,
    #[column(allow_null = true, greater_than_or_equal_field = "minimum",
             less_than_field = "strict_max")]
    optional: Option<i32>,
}

fn main() {
    let mut limits = Limits { id: 1, minimum: 1, maximum: None,
        value: 2, strict_max: 5, optional: None };
    assert!(limits.validate().is_ok());

    limits.value = 1;
    limits.maximum = Some(0);
    limits.optional = Some(5);
    assert_eq!(limits.validate().unwrap_err(), vec![
        "value must be greater than field minimum".to_string(),
        "value must be less than or equal to field maximum".to_string(),
        "optional must be less than field strict_max".to_string(),
    ]);

    limits.value = 2;
    limits.maximum = Some(5);
    limits.optional = Some(0);
    assert_eq!(limits.validate().unwrap_err(), vec![
        "optional must be greater than or equal to field minimum".to_string(),
    ]);
}
```

##### Égalité et inégalité de champs

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Requests")]
struct Request {
    #[key(is_identity = true)]
    id: i32,
    #[column(name = "Code", required, equal_to_field = "confirmation",
             error_equal_to_field = "Codes differ", not_equal_to_field = "reserved")]
    code: String,
    #[column(allow_null = true)]
    confirmation: Option<String>,
    reserved: String,
    #[column(equal_to_field = "expected")]
    accepted: bool,
    expected: bool,
}

fn main() {
    let mut request = Request { id: 1, code: "A".into(),
        confirmation: None, reserved: "B".into(), accepted: true, expected: true };
    assert!(request.validate().is_ok());

    request.code = "".into();
    request.confirmation = Some("X".into());
    request.reserved = "".into();
    request.accepted = false;
    assert_eq!(request.validate().unwrap_err(), vec![
        "Code is required".to_string(),
        "Codes differ".to_string(),
        "Code must not be equal to field reserved".to_string(),
        "accepted must be equal to field expected".to_string(),
    ]);
}
```

Ces règles sont facultatives et ne portent que sur l’entité en mémoire. Les comparaisons de dates, précision/échelle Decimal, autres types numériques et prédicats arbitraires sont hors de cet incrément. Elles ne constituent pas des contraintes de base de données.

Pour chaque chaîne présente, les erreurs suivent cet ordre : présence obligatoire/conditionnelle/chaîne vide, longueur maximale, longueur minimale, regex, `not_blank`, `one_of`, `starts_with`, `ends_with`, `contains`, puis les comparaisons de champs activées dans l’ordre fixe GT/GTE/LT/LTE/EQ/NE, enfin custom. Les bornes numériques précèdent aussi les comparaisons et custom. Des contrôles indépendants peuvent produire plusieurs messages ; les valeurs optionnelles absentes suivent uniquement les règles de présence. Préférez `not_blank` pour les noms saisis, l’appartenance pour les statuts finis et les prédicats simples pour les motifs littéraux. Validez à la frontière de l’application et conservez les contraintes de la base. Ne journalisez pas les messages originaux contenant des données définies par l’application dans des journaux publics. Les prédicats conditionnels généraux, validateurs async, précision/échelle Decimal et objets d’erreur structurés ne sont pas implémentés par ces incréments.

#### Validation du dépôt et erreurs SQLite

L’appel direct `Validatable::validate()` conserve les messages originaux. INSERT et UPDATE ordinaires rejettent les entités invalides avant l’écriture du dépôt sur les trois moteurs. Unreleased renvoie `EntityValidationError::Rejected` avec Display fixe `Entity validation failed`, sans les messages originaux comme source. Cela ne redéfinit pas returning-id, INSERT transactionnel, DELETE, mapping ni les erreurs natives.

Les INSERT/UPDATE SQLite ordinaires à clé explicite et DELETE par clé ou entité ont leurs propres catégories Busy et ConstraintViolation. L’INSERT ordinaire admissible à clé générée classe les BUSY/CONSTRAINT natifs de requête d’instruction et d’itération des lignes, pas l’admissibilité, la préparation ni l’extraction. L’INSERT transactionnel à clé explicite classe uniquement les codes natifs d’exécution d’instruction de FK, clé primaire et unicité en `SqliteInsertError::ConstraintViolation` (2104) ; les autres erreurs d’exécution restent Execute, dont BUSY, LOCKED, CHECK, NOTNULL et les contraintes de déclencheurs. COMMIT différé et nettoyage conservent des contrats distincts. Aucune nouvelle tentative n’est impliquée. Voir le [guide SQLite](docs/sqlite.md).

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

Dernier travail intégré sur les erreurs transactionnelles : [CI #405](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53200936752) sur `bcb5f1c0ebf10a1fad0296df7e7556fef8513c3e` a réussi. Voir [PR #51](https://github.com/LuigimonSoft/rquery-orm/pull/51) et [PR #50](https://github.com/LuigimonSoft/rquery-orm/pull/50) pour la classification FK/clés en double en transaction et la caractérisation de l’annulation de l’INSERT local ordinaire. Cela ne valide pas tous les terminaux ni les transactions distantes.

Base `f6fa7b6edecd4e07d45ade47b9a496ed6b9e1c2b` : [CI #328](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982) a réussi 5/5 jobs, SQLite sous Linux/macOS/Windows, PostgreSQL 16 (10 tests), SQL Server 2022 (11 tests) et Sonar. Le succès des régressions existantes ne constitue pas une acceptation commune complète. Les nouveaux exemples documentaires n’ont pas été compilés. Voir [preuves](docs/sqlite.md#verification-evidence), [changelog](CHANGELOG.md), [exemples](examples/usage.rs) et [tests](tests/).

### Licence

MIT.

<a name="contributing"></a>

## Comment contribuer

Utilisez les [tickets](https://github.com/LuigimonSoft/rquery-orm/issues) et les [pull requests](https://github.com/LuigimonSoft/rquery-orm/pulls) du dépôt pour discuter et proposer des modifications. Consultez les [tests](tests/) existants et le [workflow CI](.github/workflows/ci.yml) lors de la préparation des modifications. Le workflow comprend SQLite sous Linux, macOS et Windows ainsi que des tests d’intégration avec des services PostgreSQL et SQL Server. Distinguez la couverture existante des tests réellement exécutés ; consultez les [preuves de vérification SQLite](docs/sqlite.md#verification-evidence).
