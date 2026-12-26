#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static int copy_val(char *dst, const char *val) {
    if (!dst) return 0;
    if (!val) val = "";
    size_t n = strlen(val);
    if (n > 91) n = 91;
    memcpy(dst, val, n);
    dst[n] = '\0';
    return (int)n;
}

int property_get(const char *key, char *value, const char *default_value) {
    if (!key) return copy_val(value, default_value);
    if (strcmp(key, "service.adb.tcp.port") == 0 ||
        strcmp(key, "persist.adb.tcp.port") == 0) {
        const char *port = getenv("U60_ADB_TCP_PORT");
        return copy_val(value, (port && port[0]) ? port : "0");
    }
    if (strcmp(key, "ro.adb.secure") == 0) {
        return copy_val(value, "0");
    }
    if (strcmp(key, "ro.debuggable") == 0 ||
        strcmp(key, "service.adb.root") == 0) {
        return copy_val(value, "1");
    }
    if (strcmp(key, "persist.sys.usb.config") == 0 ||
        strcmp(key, "sys.usb.config") == 0) {
        const char *usb = getenv("U60_ADB_USB");
        return copy_val(value, (usb && strcmp(usb, "1") == 0) ? "adb" : "none");
    }
    if (strcmp(key, "ro.serialno") == 0 ||
        strcmp(key, "ro.boot.serialno") == 0) {
        const char *sn = getenv("U60_ADB_SERIAL");
        if (sn && sn[0]) return copy_val(value, sn);
    }
    return copy_val(value, default_value);
}

int8_t property_get_bool(const char *key, int8_t default_value) {
    char buf[96];
    if (property_get(key, buf, "") <= 0) return default_value;
    if (strcmp(buf, "1") == 0 || strcmp(buf, "true") == 0 || strcmp(buf, "y") == 0 || strcmp(buf, "yes") == 0 || strcmp(buf, "on") == 0)
        return 1;
    if (strcmp(buf, "0") == 0 || strcmp(buf, "false") == 0 || strcmp(buf, "n") == 0 || strcmp(buf, "no") == 0 || strcmp(buf, "off") == 0)
        return 0;
    return default_value;
}

int property_set(const char *key, const char *value) {
    (void)key;
    (void)value;
    return 0;
}

