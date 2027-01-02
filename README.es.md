# rquery-orm

[English](README.md) | [Español](README.es.md) | [Français](README.fr.md) | [简体中文](README.zh-CN.md)

## Índice

- [SQLite](#sqlite)
- [PostgreSQL](#postgresql)
- [SQL Server](#sql-server)
- [Uso compartido](#shared-usage)
- [Reglas de validación y ejemplos](#validation-rules)
- [Proyección DTO tipada](#typed-projection)
- [Count y Any](#count-any)
- [Cómo contribuir](#contributing)

ORM ligero para Rust con constructor de consultas de estilo SQL, derivación de entidades, mapeo de filas y repositorios asíncronos. Esta guía describe el código de desarrollo Unreleased, no un paquete publicado. La semántica varía por motor.

## SQLite

### Conexión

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

Las conexiones `":memory:"` independientes tienen bases separadas; los handles compartidos se refieren a la misma conexión. El cierre asíncrono explícito invalida los handles compartidos. El busy timeout inicial es de 2.000 ms por conexión, no un plazo máximo de operación. Una operación despachada puede terminar tras la cancelación.

### Entidades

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

El mapeo SQLite es opt-in. Se admite mapeo por nombre y prefijo; los campos no clave ignorados y las relaciones usan `Default`, sin carga automática de relaciones.

### Capacidades y límites

SQLite admite SELECT, filtros vinculados, INNER/LEFT JOIN, LEFT JOIN con lado derecho opcional, diccionarios de clave simple elegible, INSERT/UPDATE de clave explícita, búsqueda y DELETE simples y DELETE por entidad compuesta elegible. La búsqueda compuesta requiere todos los predicados de clave en el DSL. Se rechazan búsqueda y DELETE escalares compuestos. INSERT de clave entera generada usa un terminal separado. El callback transaccional expone solo INSERT dentro de su ámbito, no CRUD completo. No hay API pública de migraciones versionadas; las pruebas del prototipo CREATE TABLE no acreditan soporte de migraciones. Véase la [guía SQLite](docs/sqlite.md) (en inglés).

## PostgreSQL

### Conexión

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

Credenciales locales ilustrativas únicamente. PostgreSQL usa marcadores posicionales y las APIs de repositorio existentes del servidor. Véanse las [pruebas de integración](tests/it_pg.rs).

## SQL Server

### Conexión

Usa `connect_mssql`; consulta la [implementación de conexión](src/db.rs) y las [pruebas de integración](tests/it_mssql.rs) para la firma y ejemplos ejecutables. SQL Server usa sus propios marcadores de parámetros. Los ejemplos de conexión no son una guía TLS de producción.

<a name="shared-usage"></a>

## Uso compartido

### Instalación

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

Ajusta la ruta local. El manifest de desarrollo declara ORM 0.1.0 y macro local 1.1.0. Incluye los tres drivers; no hay features Cargo independientes para seleccionar motor. SQLite usa rusqlite 0.32.1 con motor incorporado. Versiones publicadas coincidentes no acreditan disponibilidad de Unreleased. Los matches exhaustivos de `DbKind` y `DatabaseRef` deben contemplar `Sqlite` o un comodín.

Para un desarrollo reproducible, usa el checkout exacto de referencia y conserva Cargo.lock del ORM; las aplicaciones consumidoras deben conservar su propio lockfile. La macro correspondiente se compila desde el código incluido y debe preceder a cualquier publicación futura del ORM. La referencia de compatibilidad es el ORM 1.0.0 publicado, no la versión del manifiesto de desarrollo. Las nuevas variantes de enum constituyen un cambio incompatible para las coincidencias exhaustivas; se propone una versión 2.0.0 del ORM para revisión del propietario, sin aprobación ni anuncio de publicación.

### Declarar una entidad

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

Ejemplo histórico de identidad orientado a servidores. INSERT ordinario SQLite requiere claves explícitas no identity. Los fragmentos históricos siguientes presuponen entidades y campos definidos por la aplicación, incluidos Countries y country_id; no forman una aplicación autónoma.

### Construir consultas

```rust
use rquery_orm::{col, on, condition, GenericRepository, JoinType, QueryExecutor};
let repo = GenericRepository::<Employees>::new(db);
let rows = repo.Select()
    .Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
    .Where(condition!(Employees::country_id == "Mex"))
    .OrderBy("Employees.HireDate DESC")
    .Top(10).to_list_async().await?;
```

### Ordenación tipada (consultas de una sola entidad)

Estos ejemplos presuponen que la tabla Employees mapeada contiene las columnas indicadas y que se dispone de una conexión apropiada para el motor elegido. El primero utiliza un campo individual sin macro y añade el identificador único del empleado como criterio explícito de desempate. El mapeo SQLite sigue siendo optativo.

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

En el segundo ejemplo, el grupo es ascendente en el orden indicado por el llamador: primero el país y después el identificador del empleado. Reutiliza el tipo Employee anterior.

```rust
use rquery_orm::{order_columns, DatabaseRef, GenericRepository, QueryExecutor};

async fn employees_by_country(db: DatabaseRef) -> anyhow::Result<Vec<Employee>> {
    let repo = GenericRepository::<Employee>::new(db);
    repo.Select()
        .OrderByAsc(order_columns!(Employee, country_id, employee_id))?
        .to_list_async().await
}
```

En `Query<T>`, `OrderByAsc` y `OrderByDesc` sustituyen el orden anterior; `ThenByAsc` y `ThenByDesc` añaden criterios a un orden primario tipado ya establecido. Un grupo tiene una sola dirección, conserva el orden de los campos y no puede estar vacío. Los campos deben pertenecer a la misma entidad base canónica; se rechazan columnas mapeadas desconocidas, ignoradas, ambiguas, no admitidas o duplicadas. Los métodos consumen el constructor de consultas y devuelven un `Result`; propaga errores con `?`. El `OrderBy(&str)` existente y las constantes de columnas de tipo cadena generadas siguen disponibles, sin cambios ni deprecación. El orden textual sustituye al tipado; este contrato tipado inicial no cubre fuentes con joins o alias, `DualQuery`, expresiones arbitrarias, orden de NULL ni equivalencia de intercalaciones.

La [CI #435 posterior a la fusión](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53265836886), sobre el código de desarrollo, verificó nueve secuencias exactas de identificadores devueltos por ejecución mediante un fixture local de cinco filas con identificador, grupo y rango enteros no nulos: SQLite en Linux, macOS y Windows, y PostgreSQL y SQL Server en CI Linux (45 aserciones en cinco ejecuciones). Cubren orden individual y agrupado ascendente y descendente, direcciones mixtas con desempate explícito, Top(2) filtrado, Top(4), Top(0) y sustitución por orden textual. El fixture no acredita el comportamiento de ordenación de fechas, intercalación de cadenas ni NULL. Los ejemplos del README no se han compilado independientemente como consumidor autónomo.

<a name="typed-projection"></a>

### Proyección DTO tipada (consultas de una sola entidad)

Utiliza `#[derive(Projection)]` para seleccionar únicamente los campos solicitados en un DTO con valores propios. El siguiente ejemplo independiente presupone una tabla Employees con las columnas mapeadas y tipos indicados (incluido Nickname anulable) y una conexión existente apropiada. El mapeo SQLite es optativo en la entidad base. El filtro SQL y el orden tipado se configuran antes de la transición consumidora `Select::<EmployeeSummary>()?`.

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

El nombre del campo DTO puede diferir del de la entidad: `#[projection(source = first_name)]` identifica el campo Rust, no la columna de la base de datos. Los campos seleccionados deben ser distintos, directamente accesibles, de la misma entidad base y del mismo tipo semántico (i32, i64, bool o String directos y sus formas Option). Se admiten alias de esos mismos tipos; no coerciones, expresiones arbitrarias, campos calculados, relaciones ni tipos no admitidos como fechas o Decimal. Se conserva el orden de declaración del DTO mediante alias de resultado internos. Los campos no seleccionados no se materializan.

Reutiliza los tipos e imports anteriores. Una consulta proyectada ofrece generación SQL comprobada y terminales de lista y fila única. Este último devuelve como máximo una fila (por tanto, Top(5) se limita a uno); el orden explícito por ID único hace determinista el ejemplo. `try_to_sql()` devuelve SQL y parámetros para inspección, sin ejecutar la consulta.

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

El contrato inicial se limita a una tabla base canónica; no admite joins, orden crudo, orígenes con alias, DualQuery, agrupaciones ni expresiones de proyección arbitrarias. `ProjectionError` (en `rquery_orm::query`) distingue planes inválidos y resultados malformados, como alias ausentes o duplicados, NULL obligatorio, tipo nativo incompatible o fallo de lectura. Un valor opcional seleccionado conserva None. Las lecturas DTO de SQL Server utilizan la API de conversión nativa; las pruebas actuales no acreditan equivalencia de metadatos para valores NULL de tipos diferentes. Se rechaza Top negativo; Top(0) devuelve una lista vacía o None después de validar el plan, el backend configurado y la habilitación SQLite, sin E/S (no valida una conexión en vivo). Los terminales de entidades existentes no cambian.

<a name="count-any"></a>

### Count y Any (consultas de una sola entidad)

Utiliza `CountAsync()` para contar las filas que coinciden (i64), incluidas las que contienen NULL en columnas no seleccionadas, y `AnyAsync()` para comprobar existencia (bool). Reutiliza DirectoryEmployee y los imports del repositorio anteriores. Cada terminal consume un Query nuevo y devuelve un `AggregateError` tipado si falla; no se materializa una entidad ni un DTO.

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

Count utiliza COUNT_BIG(*) nativo en SQL Server y COUNT(*) en PostgreSQL/SQLite. Un Top positivo limita Count, pero no modifica Any (EXISTS nativo). Top(0) devuelve 0 o false después de validar el plan, el backend configurado y la habilitación del mapeo SQLite, sin comprobar una conexión en vivo. Se rechaza Top negativo. Se conservan los parámetros de filtro existentes; el orden tipado válido no afecta la cardinalidad. Se rechazan el orden crudo, joins y nombres de tabla no canónicos. El resultado debe ser exactamente una fila/columna escalar nativa no nula, con tipo nativo correcto y conteo no negativo. Los terminales pertenecen a Query<T>, no a ProjectedQuery ni DualQuery; agrupación, distinct, suma, promedio y semántica de agregación más amplia quedan fuera del contrato inicial.

[CI #446 integrado de DTO/Count/Any en PR](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53341793483) pasó los cinco jobs, incluido Sonar: el job general Linux específico verificó 1 caso legado DTO, 14 pruebas de comportamiento y 22 casos aislados de compilación, los fixtures locales existentes PostgreSQL/SQL Server y contratos escalares nativos, y jobs de regresión SQLite en Linux, macOS y Windows (incluido Count/Any). Son pruebas acotadas del repositorio, no compilación autónoma de estos ejemplos README ni evidencia de paridad DTO específica multiplataforma, de todos los motores o de rendimiento.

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

El último fragmento presupone el alias E. Vincula valores no confiables; identificadores, alias y fragmentos OrderBy deben ser confiables. Aplican restricciones de dialecto. SQLite conserva Top(0) para resultado único; los servidores históricamente lo sustituyen por Top(1).

### Insertar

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

Este ejemplo identity está orientado a servidores. Las claves enteras generadas SQLite requieren `insert_returning_id_async` y sus precondiciones de esquema físico.

### Actualizar

```rust
let mut e = rows[0].clone();
e.last_name = "Updated".into();
repo.update_async(&e).await?;
```

Presupone un resultado no vacío.

### Eliminar

```rust
use rquery_orm::val;
repo.delete_by_key_async(val!(e.employee_id)).await?;
```

Usa terminales escalares solo para claves simples apropiadas. PostgreSQL y SQL Server conservan la búsqueda y DELETE escalares históricos por primera clave para metadata compuesta; no es comportamiento de clave compuesta completa. Usa predicados completos para búsqueda compuesta. Se requiere unicidad física; errores de filas afectadas tras escrituras no garantizan rollback. Los triggers pueden afectar filas adicionales.

<a name="validation-rules"></a>

### Validaciones

Estos ejemplos independientes muestran validación directa sin base de datos. Usa el código de desarrollo local; los ejemplos se basan en el código fuente, pero no se han compilado como programas consumidores independientes. El código generado por la macro utiliza `tiberius::Row`, `tokio_postgres::Row` y, si se usa regex, `regex::Regex`; declara las dependencias directas compatibles indicadas en la [guía SQLite](docs/sqlite.md#status-and-installation) y `regex = "1"` para el ejemplo de regex.

#### Presencia, longitud y regex

`required` rechaza cadenas vacías y valores opcionales ausentes. `allow_null` vale false por defecto en campos `Option`, mientras que `allow_empty` vale true por defecto en cadenas. `required` tiene prioridad. `min_length` y `max_length` cuentan bytes UTF-8 (Rust `str::len`), no caracteres ni grafemas: `"é"` ocupa 2 bytes, `"你"` ocupa 3. Usa `error_required`, `error_allow_null`, `error_allow_empty`, `error_min_length`, `error_max_length` y `error_regex` para elegir mensajes. Los mensajes predeterminados usan el nombre de columna mapeado. La expresión regular usa la coincidencia de Rust; emplea anclas para validar la cadena completa y un patrón válido (uno inválido puede provocar un panic al inicializar la expresión durante la validación). No se modifica el campo.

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

#### Valores no blancos y cadenas opcionales

Activa la regla con `#[column(not_blank)]` o `#[column(not_blank = true, error_not_blank = "Name cannot be blank")]` en campos de cadena reconocidos, incluidas las cadenas opcionales admitidas. Se rechazan sin modificarlos los valores presentes para los que `trim().is_empty()` de Rust (con espacios Unicode) es verdadero. `None` sigue las reglas de presencia existentes. El mensaje predeterminado usa el nombre de columna mapeado seguido de ` cannot be blank`; un mensaje personalizado requiere activar la regla. `not_blank = false` la desactiva. Las comprobaciones existentes de presencia, vacío, longitud y regex no cambian; la comprobación de blancos se ejecuta después de regex.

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

#### Límites de enteros con signo

Los límites numéricos opcionales admiten campos directos `i32`, `i64`, `Option<i32>` y `Option<i64>` (no relaciones). Usa `#[column(greater_than_or_equal = 0, less_than = 100, error_less_than = "Value must be below 100")]` para un intervalo. Las reglas disponibles son `greater_than`, `greater_than_or_equal`, `less_than` y `less_than_or_equal`; usa como máximo un límite inferior y uno superior. Los límites deben ser literales enteros decimales sin signo, sufijos ni separadores, o cadenas decimales canónicas con signo (p. ej. `"-10"`); los límites fuera del tipo y los intervalos sin enteros representables generan errores de compilación. Cada regla admite su mensaje de cadena con prefijo `error_`, solo cuando se declara esa regla. El mensaje predeterminado usa el nombre de columna mapeado, la comparación y el límite. Los valores presentes se comparan sin modificarlos; `None` sigue las reglas de presencia existentes. Ningún límite numérico se activa por defecto.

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

#### Valores literales permitidos

La pertenencia literal opcional admite solo campos directos `String` u `Option<String>` (no relaciones, alias ni tipos calificados). Por ejemplo, declara `#[column(one_of("Pending", "Paid"), error_one_of = "Invalid status")]` en un campo de estado. La lista directa y no calificada `one_of` debe contener de 1 a 64 literales de cadena normales o raw, sin sufijos (se admite una coma final); cada valor decodificado debe tener de 0 a 256 bytes UTF-8 y se rechazan valores decodificados duplicados. Los valores presentes se comparan por igualdad exacta de cadenas, sin recortar espacios, cambiar mayúsculas, normalizar Unicode ni modificar el valor. Las cadenas vacías y los espacios son miembros válidos si se enumeran, pero no anulan las comprobaciones previas de presencia, vacío, longitud, regex o blancos. La pertenencia se comprueba después de `not_blank` y antes de los tres predicados de cadena; `None` sigue las reglas de presencia existentes y no se compara. Por defecto, un valor no incluido genera el nombre de columna mapeado seguido de ` is not an allowed value`. `error_one_of` es un literal de cadena opcional sin sufijo (incluso vacío) solo junto con `one_of`; cada uno de los dos elementos se puede declarar como máximo una vez. No se activa ninguna regla de pertenencia por defecto.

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

#### Prefijo, sufijo y subcadena

Usa `starts_with = "prefix"`, `ends_with = "suffix"` y `contains = "substring"` solo en campos directos `String`/`Option<String>` (no relaciones, alias ni tipos calificados). Cada regla recibe un literal de cadena sin sufijo, de 0 a 256 bytes UTF-8 decodificados; puede aparecer una vez. `error_starts_with`, `error_ends_with` y `error_contains` son mensajes opcionales de cadena sin sufijo, solo junto a la regla correspondiente. Los literales vacíos coinciden con toda cadena presente; las comparaciones distinguen mayúsculas y minúsculas y no recortan espacios, normalizan Unicode ni modifican el valor. Los mensajes predeterminados añaden ` has invalid prefix`, ` has invalid suffix` o ` is missing required substring` al nombre de columna mapeado. Estas reglas no comparan valores opcionales ausentes.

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

#### Presencia condicional

Usa `required_when = "is_company"` en campos directos `String` u `Option<String>`; el disparador debe ser otro campo ordinario directo `bool` de la misma estructura, identificado por su nombre de campo Rust, no el nombre de columna mapeado. Se admiten identificadores Unicode ordinarios; no alias, tipos de destino calificados, relaciones, nombres de disparador raw o calificados ni disparadores `Option<bool>`. Si es verdadero rechaza una cadena vacía o `None`; si es falso siguen aplicándose todas las reglas anteriores, incluido `allow_null = false` por defecto. `required` incondicional tiene prioridad; la presencia condicional prevalece sobre el error anterior de nulo/vacío. Por sí sola no rechaza espacios en blanco; usa `not_blank`. El mensaje predeterminado es el nombre de columna mapeado seguido de ` is required`; `error_required_when` es un literal de cadena sin sufijo opcional, solo con esta regla. Cada elemento puede aparecer una vez por campo.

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

#### Validadores personalizados síncronos con nombre

Usa `custom = "function_name"` en campos ordinarios directos `String`, `i32`, `i64`, `bool` o sus formas directas `Option`. Se requiere un puntero de función síncrona segura compatible: `fn(&str) -> bool` para cadenas (incluidas las opcionales), o `fn(&i32) -> bool`, `fn(&i64) -> bool`, `fn(&bool) -> bool` para los tipos correspondientes. Cada valor presente invoca su callback una vez, después de todas las comprobaciones existentes del campo, incluso si está vacío o ha fallado otra regla. Los valores opcionales ausentes nunca lo invocan, aunque sean obligatorios o condicionalmente obligatorios. `true` no añade errores; `false` añade un mensaje con el nombre de columna mapeado y el sufijo ` fails custom validation` o el literal sin sufijo opcional `error_custom`. Cada elemento puede aparecer una vez; el mensaje requiere la regla.

Elige una ruta ordinaria con nombre (local, módulo, `crate::`, `self::`, `super::`, incluidos identificadores Unicode), no una llamada, expresión de cierre, identificador raw, espacios, trait calificado ni sintaxis genérica/turbofish explícita. La tipificación segura compatible rechaza firmas async y unsafe e incompatibilidades de argumento o retorno, pero no demuestra pureza ni excluye toda función genérica compatible inferida o constante de puntero con nombre. Los callbacks deben ser deterministas, acotados, sin pánicos ni E/S; la macro no captura pánicos ni impone pureza. No se admiten relaciones, alias ni tipos de campo calificados. Reutiliza reglas sencillas de aplicación, no restricciones de base ni comprobaciones que dependan de estado externo.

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

#### Callbacks numéricos y booleanos

La misma regla admite enteros con signo y booleanos, incluidas sus formas opcionales directas. Prefiere las cotas incorporadas para comparaciones habituales; reserva callbacks para comprobaciones reutilizables propias de la aplicación.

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

#### Comparaciones entre campos de la misma estructura

Usa `greater_than_field`, `greater_than_or_equal_field`, `less_than_field`, `less_than_or_equal_field` para comparaciones ordenadas de campos directos `i32` o `i64` y sus formas directas `Option`. `equal_to_field` y `not_equal_to_field` admiten también `String` y `bool` directos y sus formas directas `Option`. Ambos campos deben tener el mismo tipo interno admitido; se permiten operandos directo/directo, directo/opcional, opcional/directo y opcional/opcional. No hay conversiones. Cada regla compara solo cuando ambos valores están presentes. Si alguno es `None`, omite esa comparación; las reglas de presencia existentes (incluidos `required`, `required_when` y `allow_null`) siguen aplicándose de forma independiente. Las cadenas vacías presentes participan; las cadenas se comparan exactamente, sin recortar espacios, cambiar mayúsculas, normalizar Unicode ni mutar.

Cada comparación referencia otro campo ordinario no relacional de la misma estructura, por su nombre exacto de campo Rust, no el nombre de columna mapeado. Se admiten referencias hacia adelante y atrás e identificadores Unicode ordinarios. Se rechazan identificadores raw, rutas calificadas, espacios, autorreferencias o referencias desconocidas, alias con nombre distinto y tipos calificados; la macro reconoce las grafías sintácticas admitidas y no puede demostrar la resolución semántica del nombre ni rechazar todo nombre de tipo ocultado. Cada operador y su literal opcional correspondiente `error_<operator>_field` sin sufijo (por ejemplo `error_equal_to_field`) puede aparecer una vez; el mensaje requiere su regla. Las reglas distintas son independientes aunque sean contradictorias o recíprocas, sin recursión de dependencias. Los mensajes predeterminados usan el nombre de columna izquierda mapeado, la frase de comparación y el nombre exacto del campo Rust derecho, nunca valores de campos. El mensaje explícito sustituye al predeterminado.

##### Comparaciones ordenadas entre campos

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

##### Igualdad y desigualdad entre campos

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

Estas reglas son optativas y solo operan sobre la entidad en memoria. Las comparaciones de fechas, precisión/escala Decimal, otros tipos numéricos y predicados arbitrarios quedan fuera de este incremento. No son restricciones de base de datos.

Para cada cadena presente, el orden de errores es presencia obligatoria/condicional/vacío, longitud máxima, longitud mínima, regex, `not_blank`, `one_of`, `starts_with`, `ends_with`, `contains`, luego las comparaciones de campos en el orden fijo GT/GTE/LT/LTE/EQ/NE si están habilitadas, y finalmente custom. Las cotas numéricas también preceden a las comparaciones y a custom. Las comprobaciones independientes pueden producir varios mensajes; los valores opcionales ausentes siguen solo las reglas de presencia. Prefiere `not_blank` para nombres escritos por personas, pertenencia para estados finitos y predicados simples para patrones literales. Valida en el límite de la aplicación y conserva las restricciones de la base. No registres mensajes originales con datos definidos por la aplicación en registros públicos. Los predicados condicionales generales, validadores async, precisión/escala Decimal y objetos de error estructurados no están implementados por estos incrementos.

#### Validación del repositorio y errores SQLite

La llamada directa `Validatable::validate()` conserva los mensajes originales. INSERT y UPDATE ordinarios rechazan entidades inválidas antes de ejecutar escrituras del repositorio en los tres motores. Unreleased devuelve `EntityValidationError::Rejected` con Display fijo `Entity validation failed`, sin los mensajes originales como causa. Esto no redefine returning-id, INSERT transaccional, DELETE, mapeo ni errores nativos.

INSERT/UPDATE ordinarios SQLite con clave explícita y DELETE por clave o entidad tienen categorías Busy y ConstraintViolation propias. El INSERT ordinario con clave generada elegible clasifica BUSY/CONSTRAINT nativos de consulta de sentencia y pasos de fila, no de elegibilidad, preparación o extracción. INSERT transaccional con clave explícita clasifica solo los códigos nativos de ejecución de sentencia de FK, clave primaria y unicidad como `SqliteInsertError::ConstraintViolation` (2104); otros fallos de ejecución siguen siendo Execute, incluidos BUSY, LOCKED, CHECK, NOTNULL y restricciones de disparadores. COMMIT diferido y limpieza conservan contratos separados. No se implica un reintento. Consulta la [guía SQLite](docs/sqlite.md).

```rust
use rquery_orm::EntityValidationError;
if let Err(error) = repo.insert_async(&employee).await {
    if matches!(error.downcast_ref::<EntityValidationError>(), Some(EntityValidationError::Rejected)) {
        // Handle entity validation rejection.
    } else { return Err(error); }
}
```

### Repositorio dual y join tipado

```rust
use rquery_orm::{on, GenericRepository, JoinType};
let pairs: Vec<(Employees, Countries)> =
    GenericRepository::<(Employees, Countries)>::new(db)
        .Select().Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
        .Top(10).to_list_async().await?;
```

Este es el terminal de pares obligatorios. Las APIs específicas SQLite de lado derecho opcional, diccionarios, returning-id y callback transaccional no acreditan APIs equivalentes de servidores. Véase la [guía SQLite](docs/sqlite.md).

### Pruebas y compatibilidad

Último trabajo integrado de errores transaccionales: [CI #405](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53200936752) sobre `bcb5f1c0ebf10a1fad0296df7e7556fef8513c3e` terminó correctamente. Consulta [PR #51](https://github.com/LuigimonSoft/rquery-orm/pull/51) y [PR #50](https://github.com/LuigimonSoft/rquery-orm/pull/50) para la clasificación de FK/claves duplicadas en transacciones y la caracterización de cancelación del INSERT local ordinario. Esto no acredita todos los terminales ni las transacciones remotas.

Base `f6fa7b6edecd4e07d45ade47b9a496ed6b9e1c2b`: [CI #328](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982) pasó 5/5 jobs, SQLite en Linux/macOS/Windows, PostgreSQL 16 (10 pruebas), SQL Server 2022 (11 pruebas) y Sonar. El éxito de regresiones existentes no equivale a aceptación común completa. Los nuevos ejemplos documentales no se han compilado. Véanse [evidencia](docs/sqlite.md#verification-evidence), [changelog](CHANGELOG.md), [ejemplos](examples/usage.rs) y [pruebas](tests/).

### Licencia

MIT.

<a name="contributing"></a>

## Cómo contribuir

Utiliza las [incidencias](https://github.com/LuigimonSoft/rquery-orm/issues) y las [pull requests](https://github.com/LuigimonSoft/rquery-orm/pulls) del repositorio para debatir y proponer cambios. Consulta las [pruebas](tests/) existentes y el [workflow de CI](.github/workflows/ci.yml) al preparar cambios. El workflow incluye SQLite en Linux, macOS y Windows y pruebas de integración contra servicios PostgreSQL y SQL Server. Distingue la cobertura existente de las pruebas realmente ejecutadas; consulta la [evidencia de verificación de SQLite](docs/sqlite.md#verification-evidence).
