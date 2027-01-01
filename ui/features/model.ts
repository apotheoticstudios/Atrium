import type { ClothingModel } from '../clothing'

export type Model = Extract<ClothingModel, { shapes: unknown }> & {
  /** Somebody as the program for looks makes them: each normal is as long as there is light. All of them have one
   * size, so that a wider one looks wider. */
  person?: boolean
}
/** How somebody looks at it. */
export type View = {
  /** To the side and from above, as angles. */
  turn: number
  tilt: number
  /** From 1. At 1 all of it is there to see. */
  zoom: number
  /** How far it is moved, in halves of the picture. */
  move: [number, number]
}
/** As in the pictures. */
export const FRONT: View = { turn: 0.42, tilt: 0, zoom: 1, move: [0, 0] }

export function bytes(text: string) {
  const all = atob(text)
  // A loop, since there can be many millions of them.
  const numbers = new Uint8Array(all.length)
  for (let i = 0; i < all.length; i++) numbers[i] = all.charCodeAt(i)
  return numbers
}
/** The numbers of a model. Every computer that Atrium runs on has the lowest byte first too. */
export const unpack = {
  floats: (text: string) => new Float32Array(bytes(text).buffer),
  shorts: (text: string) => new Uint16Array(bytes(text).buffer),
}
/** The middle of all points, and how far the last one is from it. */
export type Frame = { middle: [number, number, number]; far: number }
/** Of a person, in the units of the game. */
const STANDING: Frame = { middle: [0, 0, 64], far: 69 }
export function around(all: Float32Array[]): Frame {
  const low = [Infinity, Infinity, Infinity]
  const high = [-Infinity, -Infinity, -Infinity]
  for (const points of all)
    points.forEach((n, i) => {
      if (n < low[i % 3]!) low[i % 3] = n
      if (n > high[i % 3]!) high[i % 3] = n
    })
  const middle = low.map((n, i) => (n + high[i]!) / 2) as [number, number, number]
  let far = 0
  for (const points of all)
    for (let i = 0; i < points.length; i += 3)
      far = Math.max(
        far,
        Math.hypot(points[i]! - middle[0], points[i + 1]! - middle[1], points[i + 2]! - middle[2]),
      )
  return { middle, far: far || 1 }
}

// People look along the second number, and the third one is up.
const POINTS = `#version 300 es
in vec3 point; in vec3 normal; in vec2 place;
uniform vec3 middle; uniform vec4 turn; uniform vec3 scale; uniform vec2 move;
out vec3 at; out vec3 way; out vec2 spot;
vec3 seen(vec3 p) {
  vec3 q = vec3(p.y * turn.x - p.x * turn.y, p.z, p.x * turn.x + p.y * turn.y);
  return vec3(q.x, q.y * turn.w - q.z * turn.z, q.y * turn.z + q.z * turn.w);
}
void main() {
  at = seen(point - middle); way = seen(normal); spot = place;
  gl_Position = vec4(at.xy * scale.xy + move, -at.z * scale.z, 1.);
}`
// The same light and colours as in the pictures, which the program for clothing draws.
const COLOURS = `#version 300 es
precision highp float;
in vec3 at; in vec3 way; in vec2 spot;
uniform sampler2D image; uniform bool painted; uniform bool smooth_; uniform bool person; uniform float hole;
out vec4 colour;
void main() {
  if (person) {
    // The same light as in figure.rs.
    vec3 to = normalize(way);
    float main_ = max(dot(to, vec3(-.4, .56, .72)) * .5 + .5, 0.);
    float fill = max(dot(to, vec3(.81, .05, .58)), 0.);
    float edge = pow(1. - max(to.z, 0.), 3.) * (to.y * .5 + .5);
    colour = vec4(vec3((.14 + .66 * main_ * main_ * main_ + .12 * fill + .14 * edge) * length(way)), 1.);
    return;
  }
  vec3 own = vec3(.75);
  if (painted) {
    vec4 here = texture(image, spot);
    if (here.a * 255. <= hole) discard;
    own = here.rgb * pow(max(max(here.r, here.g), max(here.b, 1. / 255.)), -.5);
  }
  vec3 to = normalize(smooth_ ? way : cross(dFdx(at), dFdy(at)));
  if (to.z < 0.) to = -to;
  float soft = max(dot(to, vec3(-.4, .56, .72)) * .5 + .5, 0.);
  colour = vec4(own * (.16 + .8 * soft * soft), 1.);
}`

/** Draws the model on the canvas each time that it is asked to. Nothing if this computer cannot. All
 * models with the same `frame` are as large as the first one, so that one can compare them. */
export async function paint(
  canvas: HTMLCanvasElement,
  { shapes, textures, person }: Model,
  frame: { current?: Frame } = {},
) {
  const gl = canvas.getContext('webgl2', { antialias: true })
  if (!gl) return
  const program = gl.createProgram()
  for (const [kind, text] of [
    [gl.VERTEX_SHADER, POINTS],
    [gl.FRAGMENT_SHADER, COLOURS],
  ] as const) {
    const shader = gl.createShader(kind)!
    gl.shaderSource(shader, text)
    gl.compileShader(shader)
    gl.attachShader(program, shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return
  gl.useProgram(program)
  gl.enable(gl.DEPTH_TEST)
  const to = (name: string) => gl.getUniformLocation(program, name)
  const images = await Promise.all(
    textures.map(async (url) => {
      const file = new Blob([bytes(url.slice(url.indexOf(',') + 1))], { type: 'image/png' })
      // Many textures say with this part how something shines, so it must not change the colours.
      const image = await createImageBitmap(file, {
        premultiplyAlpha: 'none',
        colorSpaceConversion: 'none',
      })
      const texture = gl.createTexture()
      gl.bindTexture(gl.TEXTURE_2D, texture)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image)
      gl.generateMipmap(gl.TEXTURE_2D)
      image.close()
      return texture
    }),
  )
  const all = shapes.map((shape) => {
    const own = gl.createVertexArray()
    gl.bindVertexArray(own)
    const points = unpack.floats(shape.points)
    for (const [name, size, numbers] of [
      ['point', 3, points],
      ['normal', 3, unpack.floats(shape.normals)],
      ['place', 2, unpack.floats(shape.places)],
    ] as const) {
      if (!numbers.length) continue
      const at = gl.getAttribLocation(program, name)
      gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
      gl.bufferData(gl.ARRAY_BUFFER, numbers, gl.STATIC_DRAW)
      gl.enableVertexAttribArray(at)
      gl.vertexAttribPointer(at, size, gl.FLOAT, false, 0, 0)
    }
    const triangles = unpack.shorts(shape.triangles)
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer())
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, triangles, gl.STATIC_DRAW)
    return { ...shape, own, points, count: triangles.length }
  })
  const { middle, far } = (frame.current ??= person
    ? STANDING
    : around(all.map(({ points }) => points)))
  return ({ turn, tilt, zoom, move }: View) => {
    const [wide, high] = [canvas.clientWidth, canvas.clientHeight].map((side) =>
      Math.round(side * devicePixelRatio),
    ) as [number, number]
    if (canvas.width !== wide || canvas.height !== high)
      Object.assign(canvas, { width: wide, height: high })
    gl.viewport(0, 0, wide, high)
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT)
    const scale = (zoom * Math.min(wide, high) * 0.96) / far
    gl.uniform3fv(to('middle'), middle)
    gl.uniform4f(to('turn'), Math.sin(turn), Math.cos(turn), Math.sin(tilt), Math.cos(tilt))
    gl.uniform3f(to('scale'), scale / wide, scale / high, 0.99 / far)
    gl.uniform2fv(to('move'), move)
    gl.uniform1i(to('person'), +!!person)
    for (const { own, normals, places, texture, hole, count } of all) {
      const image = texture === null || !places ? undefined : images[texture]
      gl.bindVertexArray(own)
      gl.bindTexture(gl.TEXTURE_2D, image ?? null)
      gl.uniform1i(to('painted'), +!!image)
      gl.uniform1i(to('smooth_'), +!!normals)
      gl.uniform1f(to('hole'), hole ?? -1)
      gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0)
    }
  }
}

/** Moves the view after a drag, in points of the screen. */
export const turned = (view: View, x: number, y: number): View => ({
  ...view,
  turn: view.turn + x * 0.01,
  tilt: Math.max(-1.4, Math.min(1.4, view.tilt + y * 0.01)),
})
/** Closer or farther. What is at this place stays there, from -1 to 1 on both sides. */
export function zoomed(view: View, by: number, [x, y]: [number, number] = [0, 0]): View {
  const zoom = Math.max(1, Math.min(8, view.zoom * by))
  const moved = (at: number, move: number) =>
    Math.max(1 - zoom, Math.min(zoom - 1, at - ((at - move) * zoom) / view.zoom)) || 0
  return { ...view, zoom, move: [moved(x, view.move[0]), moved(y, view.move[1])] }
}
