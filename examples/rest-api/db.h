#ifndef NAMI_REST_API_DB_H
#define NAMI_REST_API_DB_H

#include <sqlite3.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static sqlite3* nami_api_db = NULL;

static inline int nami_db_open(const char* path) {
    if (nami_api_db) return 0;
    if (sqlite3_open(path, &nami_api_db) != SQLITE_OK) {
        if (nami_api_db) { sqlite3_close(nami_api_db); nami_api_db = NULL; }
        return -1;
    }
    const char* ddl =
        "CREATE TABLE IF NOT EXISTS notes ("
        "  id INTEGER PRIMARY KEY AUTOINCREMENT,"
        "  title TEXT NOT NULL,"
        "  body TEXT NOT NULL"
        ");";
    char* err = NULL;
    int rc = sqlite3_exec(nami_api_db, ddl, NULL, NULL, &err);
    if (err) sqlite3_free(err);
    return (rc == SQLITE_OK) ? 0 : -1;
}

static inline int64_t nami_db_create_note(const char* title, const char* body) {
    if (!nami_api_db) return -1;
    sqlite3_stmt* stmt = NULL;
    const char* sql = "INSERT INTO notes (title, body) VALUES (?, ?);";
    if (sqlite3_prepare_v2(nami_api_db, sql, -1, &stmt, NULL) != SQLITE_OK) return -1;
    sqlite3_bind_text(stmt, 1, title ? title : "", -1, SQLITE_TRANSIENT);
    sqlite3_bind_text(stmt, 2, body ? body : "", -1, SQLITE_TRANSIENT);
    int rc = sqlite3_step(stmt);
    sqlite3_finalize(stmt);
    if (rc != SQLITE_DONE) return -1;
    return (int64_t)sqlite3_last_insert_rowid(nami_api_db);
}

static inline int nami_db_delete_note(int64_t id) {
    if (!nami_api_db) return -1;
    sqlite3_stmt* stmt = NULL;
    const char* sql = "DELETE FROM notes WHERE id = ?;";
    if (sqlite3_prepare_v2(nami_api_db, sql, -1, &stmt, NULL) != SQLITE_OK) return -1;
    sqlite3_bind_int64(stmt, 1, id);
    int rc = sqlite3_step(stmt);
    sqlite3_finalize(stmt);
    if (rc != SQLITE_DONE) return -1;
    return sqlite3_changes(nami_api_db);
}

static inline void nami_json_esc_append(char** buf, size_t* len, size_t* cap, const char* s) {
    if (!s) s = "";
    size_t slen = strlen(s);
    size_t need = *len + slen * 2 + 16;
    if (need > *cap) {
        size_t ncap = (*cap == 0) ? 256 : *cap;
        while (ncap < need) ncap *= 2;
        char* nb = (char*)realloc(*buf, ncap);
        if (!nb) return;
        *buf = nb;
        *cap = ncap;
    }
    for (size_t i = 0; i < slen; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c == '"' || c == '\\') { (*buf)[(*len)++] = '\\'; (*buf)[(*len)++] = (char)c; }
        else if (c == '\n') { (*buf)[(*len)++] = '\\'; (*buf)[(*len)++] = 'n'; }
        else if (c == '\r') { (*buf)[(*len)++] = '\\'; (*buf)[(*len)++] = 'r'; }
        else if (c == '\t') { (*buf)[(*len)++] = '\\'; (*buf)[(*len)++] = 't'; }
        else { (*buf)[(*len)++] = (char)c; }
    }
    (*buf)[*len] = '\0';
}

static inline void nami_raw_append(char** buf, size_t* len, size_t* cap, const char* s) {
    size_t slen = strlen(s);
    if (*len + slen + 1 > *cap) {
        size_t ncap = (*cap == 0) ? 256 : *cap;
        while (ncap < *len + slen + 1) ncap *= 2;
        char* nb = (char*)realloc(*buf, ncap);
        if (!nb) return;
        *buf = nb;
        *cap = ncap;
    }
    memcpy(*buf + *len, s, slen);
    *len += slen;
    (*buf)[*len] = '\0';
}

static inline const char* nami_db_list_notes_json(void) {
    static char* last_buf = NULL;
    free(last_buf);
    last_buf = NULL;
    if (!nami_api_db) return "[]";
    sqlite3_stmt* stmt = NULL;
    const char* sql = "SELECT id, title, body FROM notes ORDER BY id ASC;";
    if (sqlite3_prepare_v2(nami_api_db, sql, -1, &stmt, NULL) != SQLITE_OK) return "[]";

    size_t len = 0, cap = 0;
    nami_raw_append(&last_buf, &len, &cap, "[");
    int first = 1;
    while (sqlite3_step(stmt) == SQLITE_ROW) {
        if (!first) nami_raw_append(&last_buf, &len, &cap, ",");
        first = 0;
        int64_t id = (int64_t)sqlite3_column_int64(stmt, 0);
        const char* title = (const char*)sqlite3_column_text(stmt, 1);
        const char* body = (const char*)sqlite3_column_text(stmt, 2);
        char head[64];
        snprintf(head, sizeof(head), "{\"id\":%lld,\"title\":\"", (long long)id);
        nami_raw_append(&last_buf, &len, &cap, head);
        nami_json_esc_append(&last_buf, &len, &cap, title);
        nami_raw_append(&last_buf, &len, &cap, "\",\"body\":\"");
        nami_json_esc_append(&last_buf, &len, &cap, body);
        nami_raw_append(&last_buf, &len, &cap, "\"}");
    }
    sqlite3_finalize(stmt);
    nami_raw_append(&last_buf, &len, &cap, "]");
    return last_buf ? last_buf : "[]";
}

#endif /* NAMI_REST_API_DB_H */
