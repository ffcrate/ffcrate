#if TARGET_OS_OSX
#define GL_SILENCE_DEPRECATION
#import <OpenGL/gl.h>
#define FFGLView NSOpenGLView
#else
#import <GLKit/GLKit.h>
#import <OpenGLES/ES2/gl.h>
#define FFGLView GLKView
#endif

@interface FFGLSurface : FFGLView
@property(nonatomic) GLuint program;
@property(nonatomic, strong) NSData *vertices;
@property(nonatomic, strong) NSData *frameValues;
- (void)bind;
- (void)redraw;
- (void)releaseProgram;
@end

static const GLfloat FFDefaultGLFrame[20] = {0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};

@implementation FFGLSurface
- (void)bind {
#if TARGET_OS_OSX
    [self.openGLContext makeCurrentContext];
#else
    [EAGLContext setCurrentContext:self.context];
#endif
}
- (void)redraw {
#if TARGET_OS_OSX
    [self setNeedsDisplay:YES];
#else
    [self setNeedsDisplay];
#endif
}
- (void)releaseProgram {
    [self bind];
    if (self.program) glDeleteProgram(self.program);
    self.program = 0;
}
- (void)drawRect:(CGRect)dirty {
    if (!self.program || !self.vertices.length) return;
    [self bind];
#if TARGET_OS_OSX
    [self.openGLContext update];
    CGSize size = [self convertRectToBacking:self.bounds].size;
#else
    CGSize size = CGSizeMake(self.drawableWidth, self.drawableHeight);
#endif
    const GLfloat *frame = self.frameValues.length == sizeof(FFDefaultGLFrame) ? self.frameValues.bytes : FFDefaultGLFrame;
    glViewport(0, 0, (GLsizei)size.width, (GLsizei)size.height);
    glClearColor(frame[0], frame[1], frame[2], frame[3]);
    glEnable(GL_DEPTH_TEST);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glUseProgram(self.program);
    const GLfloat *vertices = self.vertices.bytes;
    glBindBuffer(GL_ARRAY_BUFFER, 0);
    glEnableVertexAttribArray(0);
    glVertexAttribPointer(0, 3, GL_FLOAT, GL_FALSE, 28, vertices);
    glEnableVertexAttribArray(1);
    glVertexAttribPointer(1, 4, GL_FLOAT, GL_FALSE, 28, vertices + 3);
    GLint transform = glGetUniformLocation(self.program, "u_transform");
    if (transform >= 0) glUniformMatrix4fv(transform, 1, GL_FALSE, frame + 4);
    glDrawArrays(GL_TRIANGLES, 0, (GLsizei)(self.vertices.length / 28));
#if TARGET_OS_OSX
    [self.openGLContext flushBuffer];
#endif
}
@end

@interface FFGLPlacement : NSObject
@property(nonatomic) uint64_t window;
@property(nonatomic, strong) FFVideoClip *clipView;
@property(nonatomic, strong) FFGLSurface *surface;
@end
@implementation FFGLPlacement
@end

static NSMutableDictionary<NSString *, FFGLPlacement *> *ffGLSurfaces;

static void FFGLClose(NSString *key) {
    FFGLPlacement *entry = ffGLSurfaces[key];
    if (!entry) return;
    [entry.surface releaseProgram];
    [entry.clipView removeFromSuperview];
    [ffGLSurfaces removeObjectForKey:key];
}

static FFGLSurface *FFGLNew(void) {
#if TARGET_OS_OSX
    NSOpenGLPixelFormatAttribute properties[] = {NSOpenGLPFAColorSize, 24, NSOpenGLPFAAlphaSize, 8,
        NSOpenGLPFADepthSize, 16, NSOpenGLPFADoubleBuffer, 0};
    NSOpenGLPixelFormat *format = [[NSOpenGLPixelFormat alloc] initWithAttributes:properties];
    if (!format) return nil;
    FFGLSurface *view = [[FFGLSurface alloc] initWithFrame:CGRectMake(0, 0, 1, 1) pixelFormat:format];
    view.wantsBestResolutionOpenGLSurface = YES;
    return view.openGLContext ? view : nil;
#else
    EAGLContext *context = [[EAGLContext alloc] initWithAPI:kEAGLRenderingAPIOpenGLES2];
    if (!context) return nil;
    FFGLSurface *view = [[FFGLSurface alloc] initWithFrame:CGRectMake(0, 0, 1, 1) context:context];
    view.enableSetNeedsDisplay = YES;
    view.drawableDepthFormat = GLKViewDrawableDepthFormat16;
    view.userInteractionEnabled = NO;
    return view;
#endif
}

static GLuint FFGLCompile(GLenum kind, NSString *source, NSString **error) {
#if TARGET_OS_OSX
    NSMutableString *desktop = [source mutableCopy];
    NSRegularExpression *precision = [NSRegularExpression regularExpressionWithPattern:
        @"\\bprecision\\s+(lowp|mediump|highp)\\s+\\w+\\s*;|\\b(lowp|mediump|highp)\\b" options:0 error:nil];
    [precision replaceMatchesInString:desktop options:0 range:NSMakeRange(0, desktop.length) withTemplate:@""];
    source = desktop;
#endif
    GLuint object = glCreateShader(kind);
    const char *bytes = source.UTF8String;
    glShaderSource(object, 1, &bytes, NULL); glCompileShader(object);
    GLint compiled = 0;
    glGetShaderiv(object, GL_COMPILE_STATUS, &compiled);
    if (compiled) return object;
    char log[2048] = {0};
    glGetShaderInfoLog(object, sizeof(log), NULL, log); glDeleteShader(object);
    *error = [NSString stringWithUTF8String:log] ?: @"Shader compilation failed";
    return 0;
}

static NSData *FFGLVertices(NSString *data) {
    if (!data.length || data.length > 86016 || data.length % 168) return nil;
    NSMutableData *vertices = [NSMutableData dataWithLength:data.length / 2];
    uint8_t *bytes = vertices.mutableBytes;
    for (NSUInteger i = 0; i < data.length; ++i) {
        unichar c = [data characterAtIndex:i];
        int hex = c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : -1;
        if (hex < 0) return nil;
        bytes[i / 2] |= (uint8_t)(hex << (i % 2 ? 0 : 4));
    }
    const GLfloat *values = vertices.bytes;
    for (NSUInteger i = 0; i < vertices.length / sizeof(GLfloat); ++i) if (!isfinite(values[i])) return nil;
    return vertices;
}

static void FFGLCommand(uint64_t window, NSArray<NSString *> *parts, FFSystemReply reply) {
    NSString *key = FFMediaKey(window, FFField(parts, 1)), *verb = FFField(parts, 2);
    FFGLPlacement *entry = ffGLSurfaces[key];
    if ([verb isEqual:@"close"]) { FFGLClose(key); FFReady(reply); return; }
    if ([verb isEqual:@"draw"] && entry) {
        NSArray<NSString *> *values = [FFField(parts, 3) componentsSeparatedByString:@","];
        if (values.count != 20) { FFFailed(reply, @"Invalid GL frame"); return; }
        GLfloat frame[20];
        for (NSUInteger i = 0; i < 20; ++i) {
            frame[i] = values[i].floatValue;
            if (!isfinite(frame[i])) { FFFailed(reply, @"Invalid GL frame"); return; }
        }
        entry.surface.frameValues = [NSData dataWithBytes:frame length:sizeof(frame)];
        [entry.surface redraw]; FFReady(reply); return;
    }
    if (![verb isEqual:@"upload"]) { FFFailed(reply, @"The GL surface is closed"); return; }
    NSString *vertex = FFField(parts, 3), *fragment = FFField(parts, 4);
    NSData *geometry = FFGLVertices(FFField(parts, 5));
    if (!geometry || !vertex.length || !fragment.length || vertex.length > 4096 || fragment.length > 4096) {
        FFFailed(reply, @"Invalid GL geometry or program"); return;
    }
    if (!entry && ffGLSurfaces.count >= 8) { FFFailed(reply, @"The GL surface limit was reached"); return; }
    FFGLSurface *surface = entry.surface ?: FFGLNew();
    if (!surface) { FFUnavailable(reply, @"OpenGL context"); return; }
    [surface bind];
    NSString *error;
    GLuint vs = FFGLCompile(GL_VERTEX_SHADER, vertex, &error), fs = vs ? FFGLCompile(GL_FRAGMENT_SHADER, fragment, &error) : 0;
    GLuint program = 0;
    if (vs && fs) {
        program = glCreateProgram(); glAttachShader(program, vs); glAttachShader(program, fs);
        glBindAttribLocation(program, 0, "a_position"); glBindAttribLocation(program, 1, "a_color"); glLinkProgram(program);
        GLint linked; glGetProgramiv(program, GL_LINK_STATUS, &linked);
        if (!linked) {
            char log[2048] = {0}; glGetProgramInfoLog(program, sizeof(log), NULL, log);
            error = [NSString stringWithUTF8String:log]; glDeleteProgram(program); program = 0;
        }
    }
    if (vs) glDeleteShader(vs);
    if (fs) glDeleteShader(fs);
    if (!program) { FFFailed(reply, error ?: @"Could not link the GL program"); return; }
    [surface releaseProgram]; surface.program = program; surface.vertices = geometry;
    if (!entry) {
        entry = [FFGLPlacement new]; entry.window = window; entry.surface = surface;
        if (!ffGLSurfaces) ffGLSurfaces = [NSMutableDictionary new];
        ffGLSurfaces[key] = entry;
    }
    [surface redraw]; FFReady(reply);
}

static void FFGLPlace(FFGLPlacement *entry, FFVideoPlacement item, FFVideoClip *parent) {
    if (!entry.clipView) {
        entry.clipView = [FFVideoClip new];
#if TARGET_OS_OSX
        entry.clipView.wantsLayer = YES;
#else
        entry.clipView.userInteractionEnabled = NO;
        entry.clipView.clipsToBounds = YES;
#endif
        entry.clipView.layer.masksToBounds = YES;
        [entry.clipView addSubview:entry.surface]; [parent addSubview:entry.clipView];
    }
    CGRect clip = CGRectMake(item.clip.x, item.clip.y, item.clip.width, item.clip.height);
    CGRect frame = CGRectMake(item.frame.x - item.clip.x, item.frame.y - item.clip.y, item.frame.width, item.frame.height);
    BOOL changed = entry.clipView.hidden || !CGRectEqualToRect(entry.surface.frame, frame);
    entry.clipView.frame = clip; entry.surface.frame = frame; entry.clipView.hidden = NO;
    if (changed) [entry.surface redraw];
}
