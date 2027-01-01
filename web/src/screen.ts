import { SCREEN } from "./core.ts";

export const DISPLAYS = ["crt", "crisp", "ntsc"] as const;
export type Display = (typeof DISPLAYS)[number];

const VERTEX = `#version 300 es
out vec2 uv;
void main() {
  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0;
  uv = vec2(corner.x, 1.0 - corner.y);
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}`;

const COMMON = `#version 300 es
precision highp float;
uniform sampler2D frame;
uniform vec2 cell;  // output pixels per console pixel
in vec2 uv;
out vec4 color;
const vec2 SIZE = vec2(${SCREEN.width}.0, ${SCREEN.height}.0);

// Sharp pixels whose edges are blended over one output pixel, so sizes that
// are not a multiple of the picture stay even.
vec3 sharp(vec2 position) {
  vec2 inside = fract(position);
  vec2 blend = clamp(inside * cell, 0.0, 0.5) + clamp((inside - 1.0) * cell + 0.5, 0.0, 0.5);
  return texture(frame, (floor(position) + blend) / SIZE).rgb;
}
`;

const FRAGMENTS: Readonly<Record<Display, string>> = {
  crisp: `${COMMON}
void main() {
  color = vec4(sharp(uv * SIZE), 1.0);
}`,

  crt: `${COMMON}
vec3 light(vec2 position) {
  vec3 c = texture(frame, position / SIZE).rgb;
  return c * c;
}

// One scanline: a soft beam across, resampled at the centre of its row.
vec3 beam(float x, float row) {
  vec2 at = vec2(x, row + 0.5);
  return light(at) * 0.6 + (light(at - vec2(0.45, 0.0)) + light(at + vec2(0.45, 0.0))) * 0.2;
}

void main() {
  // A cylinder more than a sphere, like the tubes it is named after.
  vec2 p = uv * 2.0 - 1.0;
  p *= 1.0 + p.yx * p.yx * vec2(0.018, 0.026);
  vec2 position = (p * 0.5 + 0.5) * SIZE;

  float row = floor(position.y - 0.5);
  float below = position.y - 0.5 - row;
  vec3 upper = beam(position.x, row);
  vec3 lower = beam(position.x, row + 1.0);
  // Bright lines are thicker than dark ones.
  vec3 widthUpper = mix(vec3(6.5), vec3(3.2), upper);
  vec3 widthLower = mix(vec3(6.5), vec3(3.2), lower);
  vec3 sum = upper * exp(-widthUpper * below * below)
           + lower * exp(-widthLower * (1.0 - below) * (1.0 - below));
  // With too few output lines the pattern would turn into moire.
  float fine = smoothstep(1.6, 2.6, cell.y);
  sum = mix(mix(upper, lower, below), sum * 1.2, fine);

  vec3 glow = vec3(0.0);
  for (int i = 0; i < 8; i++) {
    float angle = float(i) * 0.785398;
    glow += light(position + vec2(cos(angle), sin(angle)) * (i % 2 == 0 ? 2.2 : 4.0));
  }
  sum += glow * 0.028;

  // Aperture grille: vertical stripes of red, green and blue phosphor.
  float stripe = mod(floor(gl_FragCoord.x), 3.0);
  vec3 mask = vec3(stripe == 0.0, stripe == 1.0, stripe == 2.0);
  sum *= mix(vec3(1.0), mask * 0.66 + 0.78, fine);

  vec2 edge = (1.0 - abs(p)) * SIZE * cell * 0.5;
  float inside = clamp(edge.x, 0.0, 1.0) * clamp(edge.y, 0.0, 1.0);
  float vignette = 1.0 - 0.16 * dot(p * p, p * p);
  color = vec4(sqrt(sum * vignette) * inside, 1.0);
}`,

  ntsc: `${COMMON}
const mat3 TO_YIQ = mat3(0.299, 0.596, 0.211, 0.587, -0.274, -0.523, 0.114, -0.322, 0.312);
const mat3 TO_RGB = mat3(1.0, 1.0, 1.0, 0.956, -0.272, -1.106, 0.621, -0.647, 1.703);

void main() {
  vec2 position = uv * SIZE;
  // Composite video has far less bandwidth for colour than for brightness,
  // and its colour lags a little.
  float luma = 0.0;
  vec2 chroma = vec2(0.0);
  float lumaSum = 0.0;
  float chromaSum = 0.0;
  for (int i = -5; i <= 5; i++) {
    float x = float(i) * 0.6;
    vec3 yiq = TO_YIQ * texture(frame, vec2(position.x + x, floor(position.y) + 0.5) / SIZE).rgb;
    float sharpness = exp(-x * x * 2.2);
    float lag = x + 0.5;
    float softness = exp(-lag * lag * 0.32);
    luma += yiq.x * sharpness;
    chroma += yiq.yz * softness;
    lumaSum += sharpness;
    chromaSum += softness;
  }
  vec3 rgb = TO_RGB * vec3(luma / lumaSum, chroma / chromaSum * 1.12);
  float line = 0.5 - 0.5 * cos(6.283185 * fract(position.y));
  rgb *= mix(1.0, 0.8 + 0.26 * line, smoothstep(1.6, 2.6, cell.y));
  color = vec4(clamp(rgb * vec3(1.06, 1.0, 0.88) + vec3(0.016, 0.008, 0.0), 0.0, 1.0), 1.0);
}`,
};

interface Program {
  program: WebGLProgram;
  cell: WebGLUniformLocation | null;
}

/** Draws frames on a canvas, through a shader when WebGL 2 is available. */
export class Screen {
  display: Display = "crt";
  readonly #canvas: HTMLCanvasElement;
  readonly #gl: WebGL2RenderingContext | null;
  readonly #flat: CanvasRenderingContext2D | null;
  #programs: Record<Display, Program> | null = null;

  constructor(canvas: HTMLCanvasElement) {
    this.#canvas = canvas;
    // The drawing buffer is kept so that screenshots of a paused game work.
    this.#gl = canvas.getContext("webgl2", { alpha: false, antialias: false, preserveDrawingBuffer: true });
    this.#flat = this.#gl ? null : canvas.getContext("2d");
    if (this.#gl) {
      this.#setUp(this.#gl);
      canvas.addEventListener("webglcontextlost", (event) => {
        event.preventDefault();
        this.#programs = null;
      });
      canvas.addEventListener("webglcontextrestored", () => this.#setUp(this.#gl!));
    }
  }

  get hasShader(): boolean {
    return this.#gl !== null;
  }

  draw(pixels: Uint8Array<ArrayBuffer>): void {
    if (this.#flat) {
      const data = new Uint8ClampedArray(pixels);
      this.#flat.putImageData(new ImageData(data, SCREEN.width, SCREEN.height), 0, 0);
      return;
    }
    const gl = this.#gl;
    if (!gl || !this.#programs) return;
    const ratio = window.devicePixelRatio;
    const width = Math.max(SCREEN.width, Math.round(this.#canvas.clientWidth * ratio));
    const height = Math.max(SCREEN.height, Math.round(this.#canvas.clientHeight * ratio));
    if (this.#canvas.width !== width || this.#canvas.height !== height) {
      this.#canvas.width = width;
      this.#canvas.height = height;
    }
    const { program, cell } = this.#programs[this.display];
    gl.viewport(0, 0, width, height);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, SCREEN.width, SCREEN.height, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    gl.useProgram(program);
    gl.uniform2f(cell, width / SCREEN.width, height / SCREEN.height);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  #setUp(gl: WebGL2RenderingContext): void {
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, SCREEN.width, SCREEN.height);
    for (const parameter of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) {
      gl.texParameteri(gl.TEXTURE_2D, parameter, gl.CLAMP_TO_EDGE);
    }
    for (const parameter of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) {
      gl.texParameteri(gl.TEXTURE_2D, parameter, gl.LINEAR);
    }
    const [crt, crisp, ntsc] = DISPLAYS.map((display) => compile(gl, display));
    this.#programs = crt && crisp && ntsc ? { crt, crisp, ntsc } : null;
  }
}

/** Returns null when the context was lost in the meantime. */
function compile(gl: WebGL2RenderingContext, display: Display): Program | null {
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENTS[display]]] as const) {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    if (gl.isContextLost()) return null;
    throw new Error(`${display} shader: ${gl.getProgramInfoLog(program)}`);
  }
  return { program, cell: gl.getUniformLocation(program, "cell") };
}
