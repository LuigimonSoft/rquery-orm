# rquery-orm

[English](README.md) | [Español](README.es.md) | [Français](README.fr.md) | [简体中文](README.zh-CN.md)

## Índice

- [SQLite](#sqlite)
- [PostgreSQL](#postgresql)
- [SQL Server](#sql-server)
- [Uso compartido](#shared-usage)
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

### Validaciones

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

Activa la regla con `#[column(not_blank)]` o `#[column(not_blank = true, error_not_blank = "Name cannot be blank")]` en campos de cadena reconocidos, incluidas las cadenas opcionales admitidas. Se rechazan sin modificarlos los valores presentes para los que `trim().is_empty()` de Rust (con espacios Unicode) es verdadero. `None` sigue las reglas de presencia existentes. El mensaje predeterminado usa el nombre de columna mapeado seguido de ` cannot be blank`; un mensaje personalizado requiere activar la regla. `not_blank = false` la desactiva. Las comprobaciones existentes de presencia, vacío, longitud y regex no cambian; la comprobación de blancos se ejecuta después de regex.

Los límites numéricos opcionales admiten campos directos `i32`, `i64`, `Option<i32>` y `Option<i64>` (no relaciones). Usa `#[column(greater_than_or_equal = 0, less_than = 100, error_less_than = "Value must be below 100")]` para un intervalo. Las reglas disponibles son `greater_than`, `greater_than_or_equal`, `less_than` y `less_than_or_equal`; usa como máximo un límite inferior y uno superior. Los límites deben ser literales enteros decimales sin signo, sufijos ni separadores, o cadenas decimales canónicas con signo (p. ej. `"-10"`); los límites fuera del tipo y los intervalos sin enteros representables generan errores de compilación. Cada regla admite su mensaje de cadena con prefijo `error_`, solo cuando se declara esa regla. El mensaje predeterminado usa el nombre de columna mapeado, la comparación y el límite. Los valores presentes se comparan sin modificarlos; `None` sigue las reglas de presencia existentes. Ningún límite numérico se activa por defecto.

La pertenencia literal opcional admite solo campos directos `String` u `Option<String>` (no relaciones, alias ni tipos calificados). Por ejemplo, declara `#[column(one_of("Pending", "Paid"), error_one_of = "Invalid status")]` en un campo de estado. La lista directa y no calificada `one_of` debe contener de 1 a 64 literales de cadena normales o raw, sin sufijos (se admite una coma final); cada valor decodificado debe tener de 0 a 256 bytes UTF-8 y se rechazan valores decodificados duplicados. Los valores presentes se comparan por igualdad exacta de cadenas, sin recortar espacios, cambiar mayúsculas, normalizar Unicode ni modificar el valor. Las cadenas vacías y los espacios son miembros válidos si se enumeran, pero no anulan las comprobaciones previas de presencia, vacío, longitud, regex o blancos. La pertenencia se comprueba al final, después de `not_blank`; `None` sigue las reglas de presencia existentes y no se compara. Por defecto, un valor no incluido genera el nombre de columna mapeado seguido de ` is not an allowed value`. `error_one_of` es un literal de cadena opcional sin sufijo (incluso vacío) solo junto con `one_of`; cada uno de los dos elementos se puede declarar como máximo una vez. No se activa ninguna regla de pertenencia por defecto.

La llamada directa `Validatable::validate()` conserva los mensajes originales. INSERT y UPDATE ordinarios rechazan entidades inválidas antes de ejecutar escrituras del repositorio en los tres motores. Unreleased devuelve `EntityValidationError::Rejected` con Display fijo `Entity validation failed`, sin los mensajes originales como causa. Esto no redefine returning-id, INSERT transaccional, DELETE, mapeo ni errores nativos.

El INSERT ordinario SQLite con clave explícita distingue `SqliteInsertError::Busy` y `SqliteInsertError::ConstraintViolation`; estas categorías no acreditan una clasificación equivalente para otros terminales. Consulta la [guía SQLite](docs/sqlite.md) para los contratos separados de validación y errores.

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

Base `f6fa7b6edecd4e07d45ade47b9a496ed6b9e1c2b`: [CI #328](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982) pasó 5/5 jobs, SQLite en Linux/macOS/Windows, PostgreSQL 16 (10 pruebas), SQL Server 2022 (11 pruebas) y Sonar. El éxito de regresiones existentes no equivale a aceptación común completa. Los nuevos ejemplos documentales no se han compilado. Véanse [evidencia](docs/sqlite.md#verification-evidence), [changelog](CHANGELOG.md), [ejemplos](examples/usage.rs) y [pruebas](tests/).

### Licencia

MIT.

<a name="contributing"></a>

## Cómo contribuir

Utiliza las [incidencias](https://github.com/LuigimonSoft/rquery-orm/issues) y las [pull requests](https://github.com/LuigimonSoft/rquery-orm/pulls) del repositorio para debatir y proponer cambios. Consulta las [pruebas](tests/) existentes y el [workflow de CI](.github/workflows/ci.yml) al preparar cambios. El workflow incluye SQLite en Linux, macOS y Windows y pruebas de integración contra servicios PostgreSQL y SQL Server. Distingue la cobertura existente de las pruebas realmente ejecutadas; consulta la [evidencia de verificación de SQLite](docs/sqlite.md#verification-evidence).
