CREATE TABLE todos (
    -- Handed out by Postgres and never used twice.
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- The API checks titles first. This is the last line of defence.
    title      TEXT NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
    completed  BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
