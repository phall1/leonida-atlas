/**
 * Game metres to scene space and back. The scene is centred on the island so
 * single-precision positions stay exact to the millimetre.
 */
export const CENTER = { x: -3584, y: 768, sceneX: 0, sceneZ: 0 } as const

/** Game (x east, y north, z up) to scene (x east, y up, z south). */
export const toScene = (x: number, y: number, z: number): [number, number, number] => [x - CENTER.x, z, -(y - CENTER.y)]

/** Scene x and z back to game x and y. */
export const toGame = (sx: number, sz: number): [number, number] => [sx + CENTER.x, -sz + CENTER.y]
