# todo-axum-api

A Todo API in Rust, built with Axum and Postgres. The same handlers also run
inside a web page as WebAssembly, so you can try the API without a server.

**[Try it in your browser](https://cpoooo.github.io/todo-axum-api/)**

![The page after a request with a misspelled field: the todos are on the left, and on the right are the request and the API's answer, which names the wrong field](docs/page.png)

## Run it

You need [Docker](https://docs.docker.com/get-started/get-docker/).

```bash
cp .env.example .env
docker compose up --build
```

Then, in another terminal:

```bash
curl localhost:3000/todos --json '{"title": "Buy milk"}'
```

```json
{
  "todo": {
    "id": 1,
    "title": "Buy milk",
    "completed": false,
    "createdAt": "2026-12-22T22:54:31.133Z",
    "updatedAt": "2026-12-22T22:54:31.133Z"
  }
}
```

There are no accounts: anyone who can reach the API can change every todo. That's
why it only listens to your own machine. Put a login in front of it before you
open it up.

## The API

| Request | What it does | Answer |
| --- | --- | --- |
| `GET /todos` | Lists todos, newest first | `200` with `todos` and `nextBefore` |
| `POST /todos` | Adds one from `{"title"}` | `201` with `todo` |
| `GET /todos/{id}` | Reads one | `200` with `todo` |
| `PATCH /todos/{id}` | Changes `title`, `completed` or both | `200` with `todo` |
| `DELETE /todos/{id}` | Deletes one | `204` |
| `GET /health` | Says whether the database can be reached | `200` or `503` |

`GET /todos` takes three options:

- `completed=true` or `completed=false` keeps only those.
- `limit` is how many to send, from 1 to 100. It's 50 if you leave it out.
- `before` is where the next page starts. Send the `nextBefore` you were given.
  It's `null` on the last page.

A title is one line of 1 to 200 characters. Spaces around it are removed.

### Errors

Every error has a code for programs and a message for people:

```json
{ "error": { "code": "invalid_title", "message": "title can't be empty" } }
```

| Status | Codes |
| --- | --- |
| `400` | `malformed_json`, `unreadable_body`, `invalid_id`, `invalid_query` |
| `404` | `todo_not_found`, `no_such_route` |
| `405` | `method_not_allowed` |
| `413` | `body_too_large` |
| `415` | `not_json` |
| `422` | `invalid_body`, `invalid_title`, `nothing_to_change` |
| `500` | `internal_error` |
| `503` | `storage_unavailable` |

A field or option the API doesn't know is an error too, so a typo can't be
ignored without you noticing.

## How it fits together

```
src/handlers.rs        what each request does
src/todo.rs            what a todo is, and the rules for a title
src/error.rs           everything that can go wrong, and how it's worded
src/store/postgres.rs  keeps todos in Postgres      (the server)
src/store/memory.rs    keeps todos in memory        (the page and the tests)
src/main.rs            settings, logs, starting and stopping
browser/               the web page and the WebAssembly around the handlers
```

The handlers only know the `Store` trait, not which store they have. That's what
lets one set of handlers run on a server and in a browser. The tests in
`tests/api.rs` run every rule against both stores, so the two can't drift apart.

## Work on it

You need [Rust](https://rustup.rs). Start only the database, then run the API or
the tests on your machine:

```bash
docker compose up --detach --wait db
cargo run
cargo test
```

One test starts the real server, adds a todo, kills the server without warning,
starts it again and reads the todo back.

The page also needs Node and `wasm-bindgen`:

```bash
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cd browser
npm run build
npm start          # http://localhost:8080
npm ci && npm test # uses your installed Chrome
```

| Setting | Default | What it is |
| --- | --- | --- |
| `DATABASE_URL` | none, required | Where Postgres is |
| `HOST` | `127.0.0.1` | Who can connect. `0.0.0.0` is everyone |
| `PORT` | `3000` | The port |
| `RUST_LOG` | `info` | How much to log |
