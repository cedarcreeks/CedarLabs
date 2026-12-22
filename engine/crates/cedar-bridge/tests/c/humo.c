/*
 * Prueba de humo de la frontera C, compilada como la compila Swift: sólo la cabecera y la biblioteca estática.
 * Uso: humo ORIGINAL DESTINO.tif   → sale 0 si todo cuadra; si no, dice qué falló y sale 1.
 * La ejecuta scripts/verificar.sh.
 */
#include "cedar_bridge.h"
#include <stdio.h>
#include <string.h>

static int fallos = 0;
#define EXIGE(cond, ...) do { if (!(cond)) { fprintf(stderr, "humo: FALLA %s:%d: ", __FILE__, __LINE__); \
    fprintf(stderr, __VA_ARGS__); fputc('\n', stderr); fallos++; } } while (0)

int main(int argc, char **argv) {
    if (argc != 3) { fprintf(stderr, "uso: humo ORIGINAL DESTINO.tif\n"); return 2; }
    char *err = NULL;
    CedarSession *s = NULL;
    int rc = cedar_session_open(argv[1], &s, &err);
    EXIGE(rc == CEDAR_OK && s != NULL, "abrir %s: %d %s", argv[1], rc, err ? err : "");
    cedar_string_free(err); err = NULL;
    if (!s) return 1;

    char *info = NULL;
    rc = cedar_session_info_json(s, &info, &err);
    EXIGE(rc == CEDAR_OK && info && strstr(info, "\"width\""), "info: %d", rc);

    const char *doc = "{\"schema\":1,\"ops\":[{\"id\":\"e\",\"kind\":\"exposure\",\"params\":{\"ev\":0.5},"
                      "\"version\":1,\"enabled\":true}]}";
    CedarCancel *c = cedar_cancel_new();
    CedarImageBuffer b;
    memset(&b, 0, sizeof b);
    rc = cedar_session_render(s, doc, 256, 8, true, c, &b, &err);
    EXIGE(rc == CEDAR_OK, "render: %d %s", rc, err ? err : "");
    EXIGE(b.bits_per_component == 8 && (b.channels == 4 || b.channels == 1), "formato %u bits, %u canales",
          b.bits_per_component, b.channels);
    EXIGE(b.len == b.bytes_per_row * b.height && b.data != NULL, "tamaño %zu != %zu × %u", b.len, b.bytes_per_row,
          b.height);
    EXIGE(b.width <= 256 && b.height <= 256 && (b.width == 256 || b.height == 256 || b.width < 256), "lado mayor");
    cedar_buffer_free(b.owner);

    cedar_cancel_request(c);
    rc = cedar_session_render(s, NULL, 0, 16, false, c, &b, &err);
    EXIGE(rc == CEDAR_ERR_CANCELLED && err != NULL, "cancelar: %d", rc);
    cedar_string_free(err); err = NULL;

    char *rep = NULL;
    rc = cedar_session_export(s, doc, argv[1], CEDAR_EXPORT_TIFF16, 0, NULL, &rep, &err);
    EXIGE(rc == CEDAR_ERR_WOULD_OVERWRITE_ORIGINAL && rep == NULL, "sobrescribir el original: %d", rc);
    cedar_string_free(err); err = NULL;
    rc = cedar_session_export(s, doc, argv[2], CEDAR_EXPORT_TIFF16, 0, NULL, &rep, &err);
    EXIGE(rc == CEDAR_OK && rep && strstr(rep, "\"source_unchanged\":true"), "exportar: %d %s", rc, err ? err : "");

    printf("humo: %s motor=%s\n", fallos ? "FALLA" : "ok", cedar_engine_version());
    printf("%s\n%s\n", info ? info : "", rep ? rep : "");
    cedar_string_free(info);
    cedar_string_free(rep);
    cedar_string_free(err);
    cedar_cancel_free(c);
    cedar_session_free(s);
    return fallos ? 1 : 0;
}
