export function browserGL({ failed, unsupported, unhex }) {
  const surfaces = new Map();
  const identity = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

  function shader(gl, kind, source) {
    const object = gl.createShader(kind);
    gl.shaderSource(object, source);
    gl.compileShader(object);
    if (gl.getShaderParameter(object, gl.COMPILE_STATUS)) return object;
    const log = gl.getShaderInfoLog(object);
    gl.deleteShader(object);
    throw failed(String(log || "Shader compilation failed").slice(0, 2000));
  }

  function build(entry) {
    const { gl, sources, vertices } = entry;
    const program = gl.createProgram();
    const shaders = [];
    try {
      shaders.push(shader(gl, gl.VERTEX_SHADER, sources[0]));
      shaders.push(shader(gl, gl.FRAGMENT_SHADER, sources[1]));
      for (const stage of shaders) gl.attachShader(program, stage);
      gl.bindAttribLocation(program, 0, "a_position");
      gl.bindAttribLocation(program, 1, "a_color");
      gl.linkProgram(program);
      if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw failed(String(gl.getProgramInfoLog(program)).slice(0, 2000));
      const buffer = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.STATIC_DRAW);
      entry.buffer = buffer;
      entry.program = program;
    } catch (error) { gl.deleteProgram(program); throw error; }
    finally { for (const stage of shaders) gl.deleteShader(stage); }
  }

  function paint(entry) {
    const { gl, canvas, program, buffer, frame, vertices } = entry;
    if (!program || gl.isContextLost() || !canvas.isConnected) return;
    const scale = Math.min(3, devicePixelRatio || 1);
    const width = Math.min(4096, Math.max(1, Math.round(canvas.clientWidth * scale)));
    const height = Math.min(4096, Math.max(1, Math.round(canvas.clientHeight * scale)));
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    gl.viewport(0, 0, width, height);
    gl.clearColor(...frame.slice(0, 4));
    gl.enable(gl.DEPTH_TEST);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.useProgram(program);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 28, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 4, gl.FLOAT, false, 28, 12);
    const matrix = gl.getUniformLocation(program, "u_transform");
    if (matrix !== null) gl.uniformMatrix4fv(matrix, false, frame.slice(4));
    gl.drawArrays(gl.TRIANGLES, 0, vertices.length / 7);
  }

  function remove(entry, release = true) {
    entry.observer?.disconnect();
    entry.canvas.remove();
    entry.gl.deleteProgram(entry.program);
    entry.gl.deleteBuffer(entry.buffer);
    if (release) entry.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }

  function sync() {
    for (const [id, entry] of surfaces) {
      const target = document.querySelector(`[data-ff-video-surface="${CSS.escape(id)}"]`);
      if (target && entry.canvas.parentElement !== target) { target.append(entry.canvas); paint(entry); }
      else if (!target && entry.canvas.isConnected) entry.canvas.remove();
    }
  }

  function command([id, operation, first, second, third]) {
    if (!/^[1-9][0-9]{0,19}$/.test(id)) throw failed("Invalid GL surface ID");
    const previous = surfaces.get(id);
    if (operation === "close") {
      if (previous) { surfaces.delete(id); remove(previous); }
      return;
    }
    if (operation === "draw") {
      if (!previous) throw failed("The GL surface is closed");
      const values = first.split(",").map(Number);
      if (values.length !== 20 || values.some(value => !Number.isFinite(value))) throw failed("Invalid GL frame");
      previous.frame = values; paint(previous); return;
    }
    if (operation !== "upload" || !first || !second || first.length > 4096 || second.length > 4096) throw failed("Invalid GL program");
    const bytes = unhex(third);
    if (!bytes.length || bytes.length > 43008 || bytes.length % 84 !== 0) throw failed("Invalid GL triangle batch");
    const values = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const vertices = Float32Array.from({ length: bytes.length / 4 }, (_, index) => values.getFloat32(index * 4, true));
    if (vertices.some(value => !Number.isFinite(value))) throw failed("Invalid GL vertex");
    if (!previous && surfaces.size >= 8) throw failed("The GL surface limit was reached");
    const canvas = document.createElement("canvas");
    Object.assign(canvas.style, { display: "block", width: "100%", height: "100%", pointerEvents: "none" });
    canvas.setAttribute("aria-hidden", "true");
    const gl = canvas.getContext("webgl2", { alpha: true, antialias: true, premultipliedAlpha: false });
    if (!gl) throw unsupported("WebGL 2");
    const entry = { canvas, gl, sources: [first, second], vertices, frame: previous?.frame ?? [0, 0, 0, 0, ...identity] };
    try { build(entry); } catch (error) { remove(entry); throw error; }
    canvas.addEventListener("webglcontextlost", event => { event.preventDefault(); entry.program = null; });
    canvas.addEventListener("webglcontextrestored", () => {
      if (surfaces.get(id) === entry) { build(entry); paint(entry); }
    });
    if (typeof ResizeObserver === "function") {
      entry.observer = new ResizeObserver(() => paint(entry));
      entry.observer.observe(canvas);
    }
    if (previous) remove(previous);
    surfaces.set(id, entry);
    sync();
  }

  return { command, sync, dispose: () => { for (const entry of surfaces.values()) remove(entry); surfaces.clear(); } };
}
