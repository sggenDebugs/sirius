-- Extend the existing board schema from kanbandb.sql. Preserve its INT4 id,
-- title column, timestamps, and references from the existing column table.
ALTER TABLE public.board
    ADD COLUMN description VARCHAR(4000),
    ADD COLUMN owner_user_id INTEGER,
    ADD COLUMN updated_at TIMESTAMPTZ NOT NULL DEFAULT now();

ALTER TABLE public.board
    ADD CONSTRAINT board_owner_user_id_fkey
    FOREIGN KEY (owner_user_id) REFERENCES public."user" (id) ON DELETE SET NULL;

-- Refuse to proceed if existing board titles would violate the new rule.
DO $$
BEGIN
    IF EXISTS (
        SELECT lower(title)
        FROM public.board
        GROUP BY lower(title)
        HAVING count(*) > 1
    ) THEN
        RAISE EXCEPTION 'board migration cannot enforce unique names because duplicate titles already exist';
    END IF;
END;
$$;

CREATE UNIQUE INDEX board_title_unique_ci ON public.board (lower(title));
