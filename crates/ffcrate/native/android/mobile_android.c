#include <android/bitmap.h>
#include <jni.h>
#include <stdlib.h>
#include <string.h>
#include <limits.h>
#include <pthread.h>
#include "mobile_host.h"
#include "accessibility.h"

void *ffcrate_android_create(FFText, FFText);
void ffcrate_android_directories(FFText, FFText);
void *ffcrate_android_context(const void *);
uint64_t ffcrate_android_first(const void *);
bool ffcrate_android_fullscreen(const void *);
void ffcrate_android_destroy(void *);
void ffcrate_notification_complete(uint64_t, uint64_t, const uint8_t *, size_t);
void ffcrate_system_complete(uint64_t, uint64_t, const uint8_t *, size_t);

typedef struct { jstring source; FFText text; } JavaText;
static JavaVM *vm;
static JNIEnv *ui;
static jclass type;
static jclass strings;
static jclass services;
static jclass background_service;
static jmethodID service_call;
static jmethodID background_finished;
static pthread_key_t attachment;
static jobject activity;
static void *session;
static void *host;
static jmethodID window, browser, reduced, orientation, font, copy, stamp, paste, choose, export_files;
static jmethodID choose_photos, notification_command;
static jmethodID system_command;
static jmethodID video_begin, video_place;

void ff_video_layout(uint64_t window, const FFVideoPlacement *items, size_t count) {
    if (!activity || !ui) return;
    (*ui)->CallVoidMethod(ui, activity, video_begin, (jlong)window);
    for (size_t i = 0; i < count; ++i) {
        FFVideoPlacement p = items[i];
        (*ui)->CallVoidMethod(ui, activity, video_place, (jlong)window, (jlong)p.player,
            p.frame.x, p.frame.y, p.frame.width, p.frame.height, p.clip.x, p.clip.y, p.clip.width, p.clip.height);
    }
}
static jmethodID fill, text, measure, image_size, image, image_budget, clip, scale, transform, restore, stroke, blur;

#ifdef FFCRATE_WEBVIEW
typedef struct { const uint8_t *bytes; size_t len; } FFWebText;
typedef struct {
    uint64_t key, message;
    FFRect frame, clip;
    FFWebText source, origins, title;
    uint32_t options;
} FFWebPlacement;
extern void ffcrate_web_message(void *, uint64_t, uint64_t, uint64_t, FFWebText);
static jmethodID web_begin, web_add, web_end, web_available;

static jbyteArray web_bytes(FFWebText value) {
    jbyteArray result = (*ui)->NewByteArray(ui, (jsize)value.len);
    if (result && value.len) (*ui)->SetByteArrayRegion(ui, result, 0, (jsize)value.len, (const jbyte *)value.bytes);
    return result;
}

bool ff_mobile_web_available(void) {
    return activity && (*ui)->CallBooleanMethod(ui, activity, web_available);
}

void ff_sync_webviews(void *context, uint64_t window, const FFWebPlacement *placements, size_t count) {
    if (!activity) return;
    (*ui)->CallVoidMethod(ui, activity, web_begin, (jlong)window);
    for (size_t i = 0; i < count; ++i) {
        FFWebPlacement item = placements[i];
        if ((*ui)->PushLocalFrame(ui, 4) != JNI_OK) break;
        jfloat coords[] = {item.frame.x,item.frame.y,item.frame.width,item.frame.height,
            item.clip.x,item.clip.y,item.clip.width,item.clip.height};
        jfloatArray geometry = (*ui)->NewFloatArray(ui, 8);
        if (geometry) (*ui)->SetFloatArrayRegion(ui, geometry, 0, 8, coords);
        jbyteArray source = web_bytes(item.source), origins = web_bytes(item.origins), title = web_bytes(item.title);
        if (geometry && source && origins && title)
            (*ui)->CallVoidMethod(ui, activity, web_add, (jlong)item.key, (jlong)item.message,
                geometry, source, origins, title, (jint)item.options);
        (*ui)->PopLocalFrame(ui, NULL);
        if ((*ui)->ExceptionCheck(ui)) return;
    }
    (*ui)->CallVoidMethod(ui, activity, web_end);
}

static void web_message(JNIEnv *env, jobject self, jlong window, jlong key, jlong action, jbyteArray value) {
    if (!host || !value) return;
    jsize len = (*env)->GetArrayLength(env, value);
    if (len > 16384) return;
    jbyte *data = (*env)->GetByteArrayElements(env, value, NULL);
    if (!data) return;
    ffcrate_web_message(host, window, key, action, (FFWebText){(const uint8_t *)data, (size_t)len});
    (*env)->ReleaseByteArrayElements(env, value, data, JNI_ABORT);
}
#endif

static jint argb(FFColor c) {
    return (jint)(((uint32_t)c.a << 24) | ((uint32_t)c.r << 16) | ((uint32_t)c.g << 8) | c.b);
}

static FFColor color(jint value) {
    uint32_t bits = (uint32_t)value;
    return (FFColor){bits >> 16, bits >> 8, bits, bits >> 24};
}

static jstring make_text(JNIEnv *env, FFText value) {
    static const jchar empty = 0;
    return (*env)->NewString(env, value.len ? value.data : &empty, (jsize)value.len);
}

static void detach_thread(void *value) {
    if (value) (*vm)->DetachCurrentThread(vm);
}

static JNIEnv *thread_env(void) {
    JNIEnv *env = NULL;
    if (!vm) return NULL;
    jint status = (*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6);
    if (status == JNI_OK) return env;
    if (status != JNI_EDETACHED || (*vm)->AttachCurrentThreadAsDaemon(vm, &env, NULL) != JNI_OK) return NULL;
    if (pthread_setspecific(attachment, env) == 0) return env;
    (*vm)->DetachCurrentThread(vm);
    return NULL;
}

static JavaText read_text(JNIEnv *env, jstring value) {
    if (!value) return (JavaText){0};
    return (JavaText){value, {(*env)->GetStringChars(env, value, NULL), (*env)->GetStringLength(env, value)}};
}

static void release_text(JNIEnv *env, JavaText value) {
    if (value.text.data) (*env)->ReleaseStringChars(env, value.source, value.text.data);
}

static jobjectArray string_list(const FFText *values, size_t count) {
    if (count > INT_MAX) return NULL;
    jobjectArray result = (*ui)->NewObjectArray(ui, (jsize)count, strings, NULL);
    if (!result) return NULL;
    for (size_t i = 0; i < count; ++i) {
        jstring item = make_text(ui, values[i]);
        (*ui)->SetObjectArrayElement(ui, result, (jsize)i, item);
        (*ui)->DeleteLocalRef(ui, item);
    }
    return result;
}

static jlong create(JNIEnv *env, jobject self, jstring assets, jstring cache) {
    if (session) return 0;  /* One active Android Activity owns the process scene. */
    ui = env;
    activity = (*env)->NewGlobalRef(env, self);
    JavaText a = read_text(env, assets), b = read_text(env, cache);
    session = ffcrate_android_create(a.text, b.text);
    release_text(env, a);
    release_text(env, b);
    if (session) {
        host = ffcrate_android_context(session);
        return ffcrate_android_first(session);
    }
    (*env)->DeleteGlobalRef(env, activity);
    activity = NULL;
    ui = NULL;
    return 0;
}

static void destroy(JNIEnv *env, jobject self) {
    if (!activity || !(*env)->IsSameObject(env, self, activity)) return;
    ffcrate_android_destroy(session);
    host = NULL;
    session = NULL;
    (*env)->DeleteGlobalRef(env, activity);
    activity = NULL;
    ui = NULL;
}

static jboolean initial_fullscreen(JNIEnv *env, jobject self) {
    return session && ffcrate_android_fullscreen(session);
}

typedef struct { JNIEnv *env; jbyteArray result; } AccessibilityBytes;
static void accessibility_bytes(void *output, const uint8_t *bytes, size_t length) {
    AccessibilityBytes *copy = output;
    JNIEnv *env = copy->env;
    if (length > INT_MAX) return;
    copy->result = (*env)->NewByteArray(env, (jsize)length);
    if (copy->result) (*env)->SetByteArrayRegion(env, copy->result, 0, (jsize)length, (const jbyte *)bytes);
}

static jbyteArray accessibility_snapshot(JNIEnv *env, jobject self, jlong id) {
    if (!host) return NULL;
    AccessibilityBytes output = {env, NULL};
    ffcrate_accessibility_read(host, (uint64_t)id, &output, accessibility_bytes);
    return output.result;
}

static jboolean accessibility_action(JNIEnv *env, jobject self, jlong id, jlong key, jint action, jbyteArray text) {
    if (!host || !text) return false;
    jsize length = (*env)->GetArrayLength(env, text);
    if (length > 65536) return false;
    jbyte *bytes = length ? (*env)->GetByteArrayElements(env, text, NULL) : NULL;
    if (length && !bytes) return false;
    bool result = ffcrate_accessibility_action(host, (uint64_t)id, (uint64_t)key, (uint32_t)action,
        (const uint8_t *)bytes, (size_t)length);
    if (bytes) (*env)->ReleaseByteArrayElements(env, text, bytes, JNI_ABORT);
    return result;
}

static void send(JNIEnv *env, jobject self, jlong id, jint kind, jint code, jint flags,
    jfloat x, jfloat y, jfloat a, jfloat b, jstring value) {
    if (!host) return;
    FFEvent event = {kind, code, flags, x, y, a, b};
    if (value) {
        JavaText payload = read_text(env, value);
        ffcrate_mobile_event_utf16(host, id, event, payload.text);
        release_text(env, payload);
    } else {
        ffcrate_host_event(host, id, event, NULL, 0);
    }
}

static void send_bytes(JNIEnv *env, jobject self, jlong id, jint format, jbyteArray value) {
    if (!host || !value) return;
    jsize len = (*env)->GetArrayLength(env, value);
    if (len <= 0 || len > 64 * 1024 * 1024) return;
    jbyte *bytes = (*env)->GetByteArrayElements(env, value, NULL);
    if (!bytes) return;
    ffcrate_host_event(host, id, (FFEvent){.kind=13, .code=format}, (const uint8_t *)bytes, len);
    (*env)->ReleaseByteArrayElements(env, value, bytes, JNI_ABORT);
}

static void documents(JNIEnv *env, jobject self, jlong id, jlong action, jstring value, jboolean failure) {
    if (!host) return;
    JavaText payload = read_text(env, value);
    ffcrate_mobile_document_result(host, id, action, payload.text, failure);
    release_text(env, payload);
}

static jint keyboard(JNIEnv *env, jobject self, jlong id) { return host ? ffcrate_mobile_ime(host, id) : 0; }
static jboolean needs_blur(JNIEnv *env, jobject self, jlong id) {
    return host && ffcrate_host_uses_backdrop(host, id);
}
static jint background(JNIEnv *env, jobject self, jlong id) {
    return host ? argb(ffcrate_host_canvas_color(host, id)) : (jint)0xff101318;
}
static void paint(JNIEnv *env, jobject self, jlong id, jfloat width, jfloat height, jfloat density,
    jfloat sw, jfloat sh, jfloat top, jfloat right, jfloat bottom, jfloat left, jint rotation,
    jfloat system_top, jfloat system_right, jfloat system_bottom, jfloat system_left,
    jfloat visible_height, jfloat keyboard_inset) {
    if (!host) return;
    FFViewport viewport = {density, sw, sh, top, right, bottom, left, rotation,
        system_top, system_right, system_bottom, system_left, width, visible_height, keyboard_inset};
    ffcrate_host_paint(host, id, NULL, width, height, &viewport);
}

static void blur_pixels(JNIEnv *env, jobject self, jobject bitmap,
    jfloat x, jfloat y, jfloat w, jfloat h, jfloat cx, jfloat cy, jfloat cw, jfloat ch,
    jfloat radius, jfloat corners, jint tint) {
    AndroidBitmapInfo info;
    void *pixels;
    if (AndroidBitmap_getInfo(env, bitmap, &info) != ANDROID_BITMAP_RESULT_SUCCESS
        || info.format != ANDROID_BITMAP_FORMAT_RGBA_8888 || info.stride != info.width * 4
        || AndroidBitmap_lockPixels(env, bitmap, &pixels) != ANDROID_BITMAP_RESULT_SUCCESS) return;
    FFColor value = color(tint);
    ffcrate_blur_bgra(pixels, info.stride, info.height, (FFRect){x,y,w,h}, (FFRect){cx,cy,cw,ch},
        radius, corners, (FFColor){value.b,value.g,value.r,value.a}, false);
    AndroidBitmap_unlockPixels(env, bitmap);
}

extern void ffcrate_android_scan_barcode(const uint8_t *, size_t, int32_t, int32_t, const char *, void *,
    void (*)(void *, const char *));

typedef struct { JNIEnv *env; jstring result; } BarcodeResult;
static void barcode_result(void *context, const char *packet) {
    BarcodeResult *out = context;
    out->result = (*out->env)->NewStringUTF(out->env, packet);
}

static jstring scan_barcode(JNIEnv *env, jobject self, jbyteArray image, jint width, jint height, jstring formats) {
    if (!image || !formats || width < 24 || height < 24 || width > 4096 || height > 4096) return NULL;
    jsize length = (*env)->GetArrayLength(env, image);
    if ((int64_t)width * height != length || length > 4194304) return NULL;
    jbyte *pixels = (*env)->GetByteArrayElements(env, image, NULL);
    if (!pixels) return NULL;
    const char *requested = (*env)->GetStringUTFChars(env, formats, NULL);
    BarcodeResult out = {env, NULL};
    if (requested) {
        ffcrate_android_scan_barcode((const uint8_t *)pixels, (size_t)length, width, height, requested, &out, barcode_result);
        (*env)->ReleaseStringUTFChars(env, formats, requested);
    }
    (*env)->ReleaseByteArrayElements(env, image, pixels, JNI_ABORT);
    return out.result;
}

static void init_background(JNIEnv *env, jclass cls, jstring assets, jstring cache) {
    JavaText a = read_text(env, assets), b = read_text(env, cache);
    ffcrate_android_directories(a.text, b.text);
    release_text(env, a);
    release_text(env, b);
}

static void finish_background(uint64_t ticket, bool success) {
    JNIEnv *env = thread_env();
    if (!env) return;
    (*env)->CallStaticVoidMethod(env, background_service, background_finished, (jlong)ticket, (jboolean)success);
    if ((*env)->ExceptionCheck(env)) (*env)->ExceptionClear(env);
}

static jboolean start_background(JNIEnv *env, jclass cls, jstring identifier, jlong ticket) {
    JavaText name = read_text(env, identifier);
    bool started = ffcrate_background_start(name.text, ticket, finish_background);
    release_text(env, name);
    return started;
}

static void stop_background(JNIEnv *env, jclass cls, jlong ticket) { ffcrate_background_cancel(ticket); }

static void complete_packet(JNIEnv *env, jlong window_id, jlong callback, jstring packet,
        void (*complete)(uint64_t, uint64_t, const uint8_t *, size_t)) {
    if (!host || !packet) return;
    size_t size = (*env)->GetStringUTFLength(env, packet);
    if (size > 256 * 1024) return;
    const char *bytes = (*env)->GetStringUTFChars(env, packet, NULL);
    if (bytes) {
        complete(window_id, callback, (const uint8_t *)bytes, size);
        (*env)->ReleaseStringUTFChars(env, packet, bytes);
    }
}
static void complete_notice(JNIEnv *env, jobject self, jlong window_id, jlong callback, jstring packet) {
    complete_packet(env, window_id, callback, packet, ffcrate_notification_complete);
}
static void complete_system(JNIEnv *env, jobject self, jlong window_id, jlong callback, jstring packet) {
    complete_packet(env, window_id, callback, packet, ffcrate_system_complete);
}

#define METHOD(variable, name, signature) \
    variable = (*env)->GetMethodID(env, type, name, signature); if (!variable) return JNI_ERR

jint ff_mobile_jni(JavaVM *java_vm) {
    JNIEnv *env;
    if ((*java_vm)->GetEnv(java_vm, (void **)&env, JNI_VERSION_1_6) != JNI_OK) return JNI_ERR;
    vm = java_vm;
    jclass local = (*env)->FindClass(env, "dev/ffcrate/MobileActivity");
    jclass string_class = (*env)->FindClass(env, "java/lang/String");
    jclass service_class = (*env)->FindClass(env, "dev/ffcrate/HostServices");
    jclass background_class = (*env)->FindClass(env, "dev/ffcrate/BackgroundTasks");
    if (!local || !string_class || !service_class || !background_class ||
        pthread_key_create(&attachment, detach_thread) != 0) return JNI_ERR;
    type = (*env)->NewGlobalRef(env, local);
    strings = (*env)->NewGlobalRef(env, string_class);
    services = (*env)->NewGlobalRef(env, service_class);
    background_service = (*env)->NewGlobalRef(env, background_class);
    service_call = (*env)->GetStaticMethodID(env, services, "call", "(I[B)[B");
    background_finished = (*env)->GetStaticMethodID(env, background_service, "complete", "(JZ)V");
    if (!service_call || !background_finished) return JNI_ERR;
    static const JNINativeMethod background_methods[] = {
        {"initialize", "(Ljava/lang/String;Ljava/lang/String;)V", init_background},
        {"start", "(Ljava/lang/String;J)Z", start_background},
        {"cancel", "(J)V", stop_background},
    };
    if ((*env)->RegisterNatives(env, background_service, background_methods, sizeof(background_methods) / sizeof(background_methods[0])) != JNI_OK)
        return JNI_ERR;
    static const JNINativeMethod methods[] = {
        {"createScene", "(Ljava/lang/String;Ljava/lang/String;)J", create},
        {"destroyScene", "()V", destroy},
        {"initialFullscreen", "()Z", initial_fullscreen},
        {"accessibilitySnapshot", "(J)[B", accessibility_snapshot},
        {"accessibilityAction", "(JJI[B)Z", accessibility_action},
        {"sendEvent", "(JIIIFFFFLjava/lang/String;)V", send},
        {"sendImage", "(JI[B)V", send_bytes},
        {"completeNotice", "(JJLjava/lang/String;)V", complete_notice},
        {"completeSystem", "(JJLjava/lang/String;)V", complete_system},
        {"scanBarcode", "([BIILjava/lang/String;)Ljava/lang/String;", scan_barcode},
        {"finishDocuments", "(JJLjava/lang/String;Z)V", documents},
        {"inputKind", "(J)I", keyboard},
        {"needsBlur", "(J)Z", needs_blur},
        {"canvasColor", "(J)I", background},
#ifdef FFCRATE_WEBVIEW
        {"webMessage", "(JJJ[B)V", web_message},
#endif
        {"paintScene", "(JFFFFFFFFFIFFFFFF)V", paint},
        {"blurPixels", "(Landroid/graphics/Bitmap;FFFFFFFFFFI)V", blur_pixels},
    };
    if ((*env)->RegisterNatives(env, type, methods, sizeof(methods) / sizeof(methods[0])) != JNI_OK) return JNI_ERR;
    METHOD(window, "windowCommand", "(JILjava/lang/String;Z)V");
    METHOD(browser, "openBrowser", "(Ljava/lang/String;)Z");
    METHOD(notification_command, "notificationCommand", "(JJLjava/lang/String;)V");
    METHOD(system_command, "systemCommand", "(JJLjava/lang/String;)V");
    METHOD(video_begin, "videoBegin", "(J)V");
    METHOD(video_place, "videoPlace", "(JJFFFFFFFF)V");
    METHOD(reduced, "reducedMotion", "()Z");
    METHOD(orientation, "deviceOrientation", "()B");
    METHOD(copy, "copyText", "(Ljava/lang/String;)J");
    METHOD(stamp, "clipboardStamp", "()J");
    METHOD(paste, "pasteClipboard", "(JZ)V");
    METHOD(choose, "chooseDocuments", "(JJLjava/lang/String;[Ljava/lang/String;Z)Z");
    METHOD(choose_photos, "choosePhotos", "(JJII)Z");
    METHOD(export_files, "exportDocuments", "(JJ[Ljava/lang/String;)Z");
    METHOD(fill, "drawShape", "(FFFFIFZ)V");
    METHOD(text, "drawText", "(FFLjava/lang/String;Ljava/lang/String;FIIFFFF)V");
    METHOD(measure, "measureText", "(Ljava/lang/String;Ljava/lang/String;FI)F");
    METHOD(image_size, "imageSize", "(Ljava/lang/String;)J");
    METHOD(image, "drawImage", "(FFFFLjava/lang/String;IFFFFF)V");
    METHOD(image_budget, "imageBudget", "(JJJ)V");
    METHOD(clip, "pushClip", "(FFFFF)V");
    METHOD(scale, "pushScale", "(FFFF)V");
    METHOD(transform, "pushTransform", "(FFFFFF)V");
    METHOD(restore, "restoreCanvas", "()V");
    METHOD(stroke, "drawStroke", "([FFI)V");
    METHOD(blur, "drawBlur", "(FFFFFFI)V");
#ifdef FFCRATE_WEBVIEW
    METHOD(web_begin, "beginWebFrame", "(J)V");
    METHOD(web_add, "addWebFrame", "(JJ[F[B[B[BI)V");
    METHOD(web_end, "endWebFrame", "()V");
    METHOD(web_available, "hasEmbeddedBrowser", "()Z");
#endif
    font = (*env)->GetStaticMethodID(env, type, "registerFontPath", "(Ljava/lang/String;)Z");
    return font ? JNI_VERSION_1_6 : JNI_ERR;
}

void ff_mobile_window(uint64_t id, uint32_t operation, FFText title, bool full) {
    if (!activity) return;
    jstring label = make_text(ui, title);
    (*ui)->CallVoidMethod(ui, activity, window, (jlong)id, (jint)operation, label, (jboolean)full);
    (*ui)->DeleteLocalRef(ui, label);
}
bool ff_mobile_browser(FFText value) {
    if (!activity) return false;
    jstring url = make_text(ui, value);
    bool opened = (*ui)->CallBooleanMethod(ui, activity, browser, url);
    (*ui)->DeleteLocalRef(ui, url);
    return opened;
}
static void send_packet(jmethodID method, uint64_t window_id, uint64_t callback, const uint8_t *bytes, size_t length) {
    if (!activity || length > INT_MAX) return;
    char *packet = malloc(length + 1);
    if (!packet) return;
    memcpy(packet, bytes, length);
    packet[length] = 0;
    jstring value = (*ui)->NewStringUTF(ui, packet);
    free(packet);
    if (!value) return;
    (*ui)->CallVoidMethod(ui, activity, method, (jlong)window_id, (jlong)callback, value);
    (*ui)->DeleteLocalRef(ui, value);
}
void ff_notifications_command(uint64_t window_id, uint64_t callback, const uint8_t *bytes, size_t length) {
    send_packet(notification_command, window_id, callback, bytes, length);
}
void ff_system_command(uint64_t window_id, uint64_t callback, const uint8_t *bytes, size_t length) {
    send_packet(system_command, window_id, callback, bytes, length);
}

bool ff_mobile_reduced_motion(void) { return activity && (*ui)->CallBooleanMethod(ui, activity, reduced); }
uint8_t ff_mobile_orientation(void) { return activity ? (*ui)->CallByteMethod(ui, activity, orientation) : 0; }

bool ff_mobile_font(FFText value) {
    JNIEnv *env = thread_env();
    if (!env) return false;
    jstring path = make_text(env, value);
    bool registered = (*env)->CallStaticBooleanMethod(env, type, font, path);
    (*env)->DeleteLocalRef(env, path);
    return registered;
}

bool ff_mobile_service(int32_t service, const uint8_t *bytes, size_t len, void *sink,
    void (*receive)(void *, const uint8_t *, size_t)) {
    JNIEnv *env = thread_env();
    if (!env || len > INT_MAX || (*env)->PushLocalFrame(env, 8) != JNI_OK) return false;
    jbyteArray input = (*env)->NewByteArray(env, (jsize)len);
    if (input && len) (*env)->SetByteArrayRegion(env, input, 0, (jsize)len, (const jbyte *)bytes);
    jbyteArray output = input ? (*env)->CallStaticObjectMethod(env, services, service_call, service, input) : NULL;
    bool success = false;
    if (output && !(*env)->ExceptionCheck(env)) {
        jsize length = (*env)->GetArrayLength(env, output);
        jbyte *result = (*env)->GetByteArrayElements(env, output, NULL);
        if (result) {
            receive(sink, (const uint8_t *)result, length);
            (*env)->ReleaseByteArrayElements(env, output, result, JNI_ABORT);
            success = true;
        }
    }
    if ((*env)->ExceptionCheck(env)) (*env)->ExceptionClear(env);
    (*env)->PopLocalFrame(env, NULL);
    return success;
}

uint64_t ff_mobile_copy(FFText value) {
    if (!activity) return 0;
    jstring string = make_text(ui, value);
    uint64_t token = (*ui)->CallLongMethod(ui, activity, copy, string);
    (*ui)->DeleteLocalRef(ui, string);
    return token;
}
uint64_t ff_mobile_clipboard_stamp(void) { return activity ? (*ui)->CallLongMethod(ui, activity, stamp) : 0; }
void ff_mobile_paste(uint64_t id, bool rich) {
    if (activity) (*ui)->CallVoidMethod(ui, activity, paste, (jlong)id, (jboolean)rich);
}
bool ff_mobile_choose(uint64_t id, uint64_t action, FFText title, const FFText *extensions, size_t count, bool multi) {
    if (!activity) return false;
    jobjectArray list = string_list(extensions, count);
    jstring label = make_text(ui, title);
    bool shown = list && (*ui)->CallBooleanMethod(ui, activity, choose, (jlong)id, (jlong)action, label, list, (jboolean)multi);
    (*ui)->DeleteLocalRef(ui, list);
    (*ui)->DeleteLocalRef(ui, label);
    return shown;
}
bool ff_mobile_export(uint64_t id, uint64_t action, const FFText *paths, size_t count) {
    if (!activity) return false;
    jobjectArray list = string_list(paths, count);
    bool shown = list && (*ui)->CallBooleanMethod(ui, activity, export_files, (jlong)id, (jlong)action, list);
    (*ui)->DeleteLocalRef(ui, list);
    return shown;
}

bool ff_mobile_choose_photos(uint64_t id, uint64_t action, uint8_t kind, uint32_t limit) {
    return activity && (*ui)->CallBooleanMethod(ui, activity, choose_photos,
        (jlong)id, (jlong)action, (jint)kind, (jint)limit);
}

void ff_mobile_fill(void *canvas, FFRect r, FFColor c, float radius, bool ellipse) {
    (*ui)->CallVoidMethod(ui, activity, fill, r.x, r.y, r.width, r.height, argb(c), radius, (jboolean)ellipse);
}
void ff_mobile_text(void *canvas, FFPoint at, FFText value, FFText name, float size, uint32_t traits, FFColor c, FFRect frame) {
    if (!value.len) return;
    jstring content = make_text(ui, value), family = make_text(ui, name);
    (*ui)->CallVoidMethod(ui, activity, text, at.x, at.y, content, family, size, (jint)traits, argb(c),
        frame.x, frame.y, frame.width, frame.height);
    (*ui)->DeleteLocalRef(ui, content);
    (*ui)->DeleteLocalRef(ui, family);
}
float ff_mobile_measure(void *canvas, FFText value, FFText name, float size, uint32_t traits) {
    if (!value.len) return 0;
    jstring content = make_text(ui, value), family = make_text(ui, name);
    float length = (*ui)->CallFloatMethod(ui, activity, measure, content, family, size, (jint)traits);
    (*ui)->DeleteLocalRef(ui, content);
    (*ui)->DeleteLocalRef(ui, family);
    return length;
}
FFSize ff_mobile_image_size(FFText value) {
    if (!value.len) return (FFSize){0, 0};
    jstring path = make_text(ui, value);
    if (!path) return (FFSize){0, 0};
    uint64_t size = (uint64_t)(*ui)->CallLongMethod(ui, activity, image_size, path);
    (*ui)->DeleteLocalRef(ui, path);
    return (FFSize){(uint32_t)(size >> 32), (uint32_t)size};
}
void ff_mobile_image(void *canvas, FFRect r, FFText value, uint32_t fit, FFRect crop, float opacity) {
    if (!value.len) return;
    jstring path = make_text(ui, value);
    (*ui)->CallVoidMethod(ui, activity, image, r.x, r.y, r.width, r.height, path, (jint)fit,
        crop.x, crop.y, crop.width, crop.height, opacity);
    (*ui)->DeleteLocalRef(ui, path);
}
void ff_mobile_image_budget(uint64_t item, uint64_t total, uint64_t epoch) {
    (*ui)->CallVoidMethod(ui, activity, image_budget, (jlong)(item > INT_MAX ? INT_MAX : item),
        (jlong)(total > INT_MAX / 2 ? INT_MAX / 2 : total), (jlong)epoch);
}
void ff_mobile_clip(void *canvas, FFRect r, float radius) {
    (*ui)->CallVoidMethod(ui, activity, clip, r.x, r.y, r.width, r.height, radius);
}
void ff_mobile_scale(void *canvas, FFPoint at, float x, float y) {
    (*ui)->CallVoidMethod(ui, activity, scale, at.x, at.y, x, y);
}
void ff_mobile_restore(void *canvas) { (*ui)->CallVoidMethod(ui, activity, restore); }
void ff_mobile_transform(void *canvas, FFAffine t) {
    (*ui)->CallVoidMethod(ui, activity, transform, t.a, t.b, t.c, t.d, t.tx, t.ty);
}
void ff_mobile_stroke(void *canvas, const FFPoint *coords, size_t count, float width, FFColor c) {
    if (count < (width == 0 ? 3 : 2) || count > INT_MAX / 2 || width < 0 || !c.a) return;
    jfloatArray vertices = (*ui)->NewFloatArray(ui, (jsize)(count * 2));
    if (!vertices) return;
    (*ui)->SetFloatArrayRegion(ui, vertices, 0, (jsize)(count * 2), (const jfloat *)coords);
    (*ui)->CallVoidMethod(ui, activity, stroke, vertices, width, argb(c));
    (*ui)->DeleteLocalRef(ui, vertices);
}
void ff_mobile_blur(void *canvas, FFRect r, float radius, float corners, FFColor tint) {
    (*ui)->CallVoidMethod(ui, activity, blur, r.x, r.y, r.width, r.height, radius, corners, argb(tint));
}
