# Board and card service

## Board API

Apply `migrations/0001_create_board.sql` to the existing database schema.
Start the service with `DATABASE_URL` and the same `JWT_SECRET`
used by `auth_service`. It listens on `127.0.0.1:8081` by default. Set
`BOARD_BIND_ADDR` to change the bind address.

- `GET /api/boards` lists boards owned by the authenticated user. Admins can
  list every board.
- `POST /api/boards` creates a board for users whose database role is
  `project_manager` or `admin`. Send JSON with a required `title` and optional
  `description`.
- `PUT /api/boards/{id}` updates the name and description for the owner or an
  admin.

Requests accept the auth service's `auth_token` cookie or an
`Authorization: Bearer <token>` header. Board titles are unique
case-insensitively across all boards. New boards record their owner. Existing
boards keep a null owner until an administrator assigns one.

## Building

The service uses SQLx compile-time query checking. A compatible PostgreSQL
database may be available during a build, in which case set `DATABASE_URL` to
its connection URL before running Cargo. The database must have the schema
expected by the service queries.

For builds without a database connection, SQLx offline mode can be used only
when the matching query metadata is available in the repository. Database
availability is environment-dependent and is not guaranteed for every build.

## Running database tests with a disposable PostgreSQL instance

The CRUD integration tests read `TEST_DATABASE_URL` from the test process
environment and load `sirius-backend/.env` when run through Cargo. If the
variable is absent, the database tests skip. Use a disposable local database
because the tests connect to the database named by this URL.

The tests create a PostgreSQL temporary table named `board` on their single
pooled connection, so no application schema setup is needed. Install the
PostgreSQL server tools (`initdb`, `pg_ctl`, `postgres`, `psql` and `pg_tmp`) and run the
following from the repository root in Bash:

```bash
export TEST_DATABASE_URL="$(pg_tmp)"
cargo test --manifest-path sirius-backend/board_card_service/Cargo.toml --test board_crud
```

The local server listens only on its Unix socket. The temporary cluster and
test data are removed when the shell exits. Keep the shell open while running
the test command so the server remains available.

The URL from `pg_tmp` is provided to the test process only. It does not need to
be added to `.env` or committed to the repository.

## Test plan

Use a disposable PostgreSQL database with the same `board` schema as the
service. Database cases must not run against production or shared data. Unless
otherwise stated, a passing case means the operation completes with the
expected result and leaves the database in the stated condition.

### 1. Cargo layout and build

- **Clean checkout build:** Run the documented Cargo check/build command from
  a clean checkout. Expect Cargo to resolve the package and compile it.
- **Workspace resolution:** Run the package command from the repository root
  and from the service directory. Expect both supported invocation forms to
  resolve the intended package consistently.
- **Database available:** With `DATABASE_URL` pointing to a compatible
  PostgreSQL schema, run the build with SQLx online checking. Expect query
  checking and compilation to succeed.
- **Database unavailable, offline metadata present:** Enable SQLx offline mode
  and build without a reachable database. Expect success when metadata matches
  the source queries.
- **Offline metadata missing or stale:** Repeat with metadata unavailable or
  deliberately out of date in an isolated checkout. Expect a clear build
  failure identifying the unchecked or mismatched query; do not silently
  accept a build as verified.
- **Incompatible schema:** Point online checking at a database without the
  required table or columns. Expect compile-time query checking to fail and
  identify the schema mismatch.

### 2. Database URL configuration

- **Environment URL:** Set `DATABASE_URL` to a valid URL and start the binary.
  Expect it to connect without printing credentials.
- **Missing URL:** Remove `DATABASE_URL` and start the binary. Expect a clear
  `DATABASE_URL must be set` error and a non-success exit status.
- **Malformed URL:** Supply a malformed URL. Expect a clear connection/config
  failure and a non-success exit status, with no secret value in the error.
- **Unreachable database:** Use a valid URL to a closed port. Expect a clear
  connection failure and a non-success exit status, without a panic.
- **`.env` loading:** With no process-level URL and a local `.env` containing a
  valid URL, start the binary. Expect the URL to be loaded. Then verify a
  process-level `DATABASE_URL` takes precedence over the `.env` value.
- **Malformed `.env`:** Provide an unreadable or invalid `.env` file. Expect a
  useful startup error rather than silently ignoring the file.

### 3. SQLx reproducibility

- **Online mode:** Build with a reachable compatible database and confirm all
  compile-time queries are checked against it.
- **Offline mode:** Build with `SQLX_OFFLINE=true` and no database connection.
  Expect success only when committed metadata matches every compile-time
  query.
- **Changed query/schema:** In an isolated test copy, alter a query or schema
  without refreshing metadata. Expect offline checking to fail. Regenerate
  metadata against the intended schema and repeat; expect success.
- **Fresh clone:** Verify the metadata needed for the chosen offline workflow
  is present in version control and usable without relying on ignored local
  files.

### 4. Board ID type consistency

- **Type alignment:** Confirm the database `board.id` column is PostgreSQL
  `INT4` and Rust model, arguments, and results use `i32`. Expect SQLx type
  checking/build to succeed.
- **Minimum and maximum IDs:** Create/read/delete rows with `i32::MIN` and
  `i32::MAX` in a disposable schema if the schema permits explicit IDs.
  Expect values to round-trip exactly.
- **Out-of-range value:** Attempt to bind an ID outside the `i32` range from a
  caller that parses a wider integer. Expect validation/conversion to reject
  it before the database call; no truncation or wraparound.
- **Schema mismatch:** Change the test schema column to `BIGINT` without
  adapting code/metadata. Expect SQLx checking to expose the mismatch rather
  than silently narrowing values.

### Board CRUD edge cases

- **Empty database:** List boards when none exist. Expect an empty vector.
- **Several rows:** List multiple boards. Expect each row's ID, title, and
  timestamp to be returned.
- **Duplicate ID:** Create a board using an existing primary key. Expect a
  database uniqueness error and no extra row.
- **Empty and long titles:** Create and rename with an empty title and with a
  title at the schema's maximum permitted length. Expect behavior to match
  documented/schema constraints; over-limit input should return a database
  error without corrupting the existing row.
- **Rename missing ID:** Rename a nonexistent ID. Expect a no-row error from
  `fetch_one` and no changes to other boards.
- **Delete missing ID:** Delete a nonexistent ID. Expect a no-row error and
  no changes to other boards.
- **Repeated delete:** Delete the same ID twice. Expect first deletion to
  return that ID and the second to report no row.
- **Concurrent duplicate create:** Run two creates for the same ID at once.
  Expect at most one success, with the other receiving a uniqueness error.
- **Database disconnect during operation:** Drop the database connection or
  stop the test database during a CRUD call. Expect a returned SQLx error,
  not a panic or fabricated success.
