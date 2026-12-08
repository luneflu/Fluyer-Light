#include "naett.h"
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <unistd.h>
#endif

static int g_init = 0;

void fl_http_init(void *vm) {
    if (!g_init) {
        naettInit((naettInitData)vm);
        g_init = 1;
    }
}

/* Synchronous GET via naett. Returns malloc'd body (caller frees with fl_http_free),
   or NULL on failure / non-200 status. */
unsigned char *fl_http_get(const char *url, int *out_len) {
    if (!g_init) {
        naettInit(NULL);
        g_init = 1;
    }
    naettReq *req = naettRequest(url, naettHeader("User-Agent", "fluyer-light/0.1"), naettTimeout(6000));
    if (!req) return NULL;
    naettRes *res = naettMake(req);
    if (!res) {
        naettFree(req);
        return NULL;
    }
    while (!naettComplete(res)) {
#ifdef _WIN32
        Sleep(10);
#else
        usleep(10000);
#endif
    }
    unsigned char *copy = NULL;
    if (naettGetStatus(res) == 200) {
        int len = 0;
        const void *body = naettGetBody(res, &len);
        if (body && len > 0) {
            copy = (unsigned char *)malloc((size_t)len);
            if (copy) {
                memcpy(copy, body, (size_t)len);
                *out_len = len;
            }
        }
    }
    naettClose(res);
    naettFree(req);
    return copy;
}

void fl_http_free(unsigned char *p) {
    free(p);
}
