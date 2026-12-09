-- Migration: create assistant_permission_levels table -- an Assistant Permission's level per domain
-- (ADR-0070, ADR-0076). domain is the tools' domain key (AssistantTool::domain, such as `tags`). A
-- domain with no row is Off, so Off is never stored. Removing the Permission removes its levels.

CREATE TABLE IF NOT EXISTS assistant_permission_levels (
    permission_id UUID NOT NULL REFERENCES assistant_permissions (id) ON DELETE CASCADE,
    domain TEXT NOT NULL,
    level TEXT NOT NULL CHECK (level IN ('read', 'read-write')),
    PRIMARY KEY (permission_id, domain)
);
