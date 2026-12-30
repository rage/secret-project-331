CREATE TYPE exercise_numbering AS ENUM ('per_chapter', 'course_wide', 'off');
-- Courses that exist before numbering get 'off'; only courses created afterwards default to numbers.
ALTER TABLE courses
ADD COLUMN exercise_numbering exercise_numbering NOT NULL DEFAULT 'off';
ALTER TABLE courses
ALTER COLUMN exercise_numbering
SET DEFAULT 'per_chapter';
COMMENT ON COLUMN courses.exercise_numbering IS 'How the course numbers its exercises in the material and to native clients: per_chapter (3.2), course_wide (17) or off. Numbers are derived from material order, never stored.';
