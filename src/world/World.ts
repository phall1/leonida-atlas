/**
 * The world: a three.js group lent to effect-three, streaming its tiles as the
 * camera moves. Each frame (`update`) it picks the tiles to draw from the
 * quadtree by distance, asks the queue for what is missing (nearest first),
 * builds meshes for what arrived within a time budget, and evicts what has
 * not been drawn for a while.
 */
import {
  Box3,
  type Camera,
  CircleGeometry,
  Frustum,
  Group,
  InstancedMesh,
  Matrix4,
  Mesh,
  type Object3D,
  type PerspectiveCamera,
  type Raycaster,
  SphereGeometry,
  Vector3
} from "three"
import { type Building, heightAt as heightAtTile, type Manifest, MAX_LEVEL, type Tile, tileOrigin, tileSize, tileUrl } from "./format.ts"
import {
  buildingMaterial,
  oceanMaterial,
  roadMaterial,
  skyMaterial,
  terrainMaterial,
  vegetationMaterial
} from "./materials.ts"
import { buildingGeometry, occupancy, palmGeometry, plantMatrices, plants, roadGeometry, terrainGeometry, treeGeometry } from "./meshes.ts"
import { toGame, toScene } from "./scene.ts"
import { TileQueue } from "./stream.ts"

type Node = {
  readonly key: string
  readonly level: number
  readonly col: number
  readonly row: number
  state: "idle" | "loading" | "arrived" | "ready" | "failed"
  tile?: Tile
  /** Terrain mesh. */
  terrain?: Mesh
  /** Roads and buildings this tile owns. */
  features?: Group
  /** Trees and palms (level 3 only), built on first draw. */
  plants?: Group
  readonly box: Box3
  lastDrawn: number
}

export type WorldStats = {
  readonly drawn: number
  readonly ready: number
  readonly pending: number
  readonly bytes: number
  readonly loaded: number
  readonly buildings: number
}

const childKeys = (level: number, col: number, row: number) =>
  [[0, 0], [1, 0], [0, 1], [1, 1]].map(([dc, dr]) => [level + 1, col * 2 + dc!, row * 2 + dr!] as const)

export class World extends Group {
  private readonly nodes = new Map<string, Node>()
  private readonly exists = new Set<string>()
  private readonly queue: TileQueue
  private readonly materials = {
    terrain: terrainMaterial(),
    road: roadMaterial(),
    building: buildingMaterial(),
    plant: vegetationMaterial()
  }
  private readonly palm = palmGeometry()
  private readonly tree = treeGeometry()
  private readonly tiles = new Group()
  private readonly sky: Mesh
  private readonly ocean: Mesh
  private readonly frustum = new Frustum()
  private readonly viewProjection = new Matrix4()
  private readonly eye = new Vector3()
  private readonly arrived: Array<{ node: Node; tile: Tile }> = []
  private frame = 0
  /** How eagerly tiles refine: distance below which a tile splits, in tile sizes. */
  detail = 1.7
  /** Called once the first tiles are on screen. */
  onFirstDraw?: () => void
  private firstDrawn = false
  stats: WorldStats = { drawn: 0, ready: 0, pending: 0, bytes: 0, loaded: 0, buildings: 0 }

  constructor(readonly manifest: Manifest, readonly base: string) {
    super()
    this.name = "world"
    this.queue = new TileQueue((key) => {
      const [level, rest] = key.split("/") as [string, string]
      const [col, row] = rest.split("_").map(Number) as [number, number]
      return tileUrl(base, Number(level), col, row)
    })
    for (const level of manifest.tiles) for (const key of level) this.exists.add(key)
    this.sky = new Mesh(new SphereGeometry(1, 48, 24), skyMaterial())
    this.sky.renderOrder = -2
    this.sky.frustumCulled = false
    const sea = oceanMaterial()
    sea.depthWrite = false
    this.ocean = new Mesh(new CircleGeometry(1, 96).rotateX(-Math.PI / 2), sea)
    this.ocean.renderOrder = -1
    this.ocean.frustumCulled = false
    this.tiles.name = "tiles"
    this.add(this.sky, this.ocean, this.tiles)
  }

  private node(level: number, col: number, row: number): Node | undefined {
    const key = `${level}/${col}_${row}`
    if (!this.exists.has(key)) return undefined
    let node = this.nodes.get(key)
    if (!node) {
      const size = tileSize(level)
      const { x, y } = tileOrigin(level, col, row)
      const [ax, , az] = toScene(x, y, 0)
      const [bx, , bz] = toScene(x + size, y + size, 0)
      const box = new Box3(new Vector3(Math.min(ax, bx), -40, Math.min(az, bz)), new Vector3(Math.max(ax, bx), 450, Math.max(az, bz)))
      node = { key, level, col, row, state: "idle", box, lastDrawn: -1 }
      this.nodes.set(key, node)
    }
    return node
  }

  private request(node: Node, priority: number) {
    if (node.state === "ready" || node.state === "failed" || node.state === "arrived") return
    node.state = "loading"
    this.wanted.add(node.key)
    if (this.prefetching) this.prefetchedKeys.add(node.key)
    this.queue.request(
      node.key,
      priority,
      (tile) => {
        node.state = "arrived"
        this.arrived.push({ node, tile })
      },
      () => {
        node.state = "failed"
      }
    )
  }

  private wanted = new Set<string>()

  /** Distance from the eye to a node's box, in metres. */
  private distanceTo(node: Node, eye: Vector3) {
    return node.box.distanceToPoint(eye)
  }

  private splits(node: Node, eye: Vector3) {
    if (node.level >= MAX_LEVEL) return false
    return this.distanceTo(node, eye) < tileSize(node.level) * this.detail
  }

  /** Walks the quadtree: draws what is ready at the right level, requests what is missing. */
  private visit(node: Node, eye: Vector3, draw: Set<Node>, features: Set<Node>, prefetch: boolean) {
    const distance = this.distanceTo(node, eye)
    if (node.state !== "ready") {
      this.request(node, node.level * 2000 + distance)
      return
    }
    if (!prefetch && !this.frustum.intersectsBox(node.box)) return
    if (this.splits(node, eye)) {
      const kids = childKeys(node.level, node.col, node.row)
        .map(([l, c, r]) => this.node(l, c, r))
        .filter((k): k is Node => k !== undefined)
      if (kids.length === 4) {
        for (const k of kids) if (k.state !== "ready") this.request(k, k.level * 2000 + this.distanceTo(k, eye) - 500)
        if (kids.every((k) => k.state === "ready" || k.state === "failed")) {
          // Level 2 keeps its roads and buildings over its level-3 children.
          if (node.level === 2) features.add(node)
          for (const k of kids) if (k.state === "ready") this.visit(k, eye, draw, features, prefetch)
          return
        }
      }
    }
    draw.add(node)
    features.add(node)
  }

  /** Starts loading the tiles a camera at `eye` will need (for fly-tos). */
  prefetch(eye: readonly [number, number, number]) {
    const at = new Vector3(...eye)
    this.prefetchedKeys = new Set()
    this.prefetchedAt = performance.now()
    this.prefetching = true
    for (const key of this.manifest.tiles[0] ?? []) {
      const [, rest] = key.split("/") as [string, string]
      const [c, r] = rest.split("_").map(Number) as [number, number]
      const root = this.node(0, c, r)
      if (root) this.visit(root, at, new Set(), new Set(), true)
    }
    this.prefetching = false
  }

  /** Ground height (scene y) under scene (x, z), from the finest loaded tile; 0 when unknown. */
  groundAt(sx: number, sz: number): number {
    const [gx, gy] = toGame(sx, sz)
    for (let level = MAX_LEVEL; level >= 0; level--) {
      const size = tileSize(level)
      const col = Math.floor((gx - this.manifest.origin.x) / size)
      const row = Math.floor((gy - this.manifest.origin.y) / size)
      const node = this.nodes.get(`${level}/${col}_${row}`)
      if (node?.tile) return Math.max(0, heightAtTile(node.tile, gx, gy))
    }
    return 0
  }

  /** The nearest building on screen along a ray, with where the ray met it (scene metres). */
  pickBuilding(raycaster: Raycaster): { building: Building; point: Vector3 } | undefined {
    const meshes: Array<Object3D> = []
    for (const group of this.tiles.children) {
      if (!group.visible) continue
      for (const child of group.children) if (child.name === "buildings") meshes.push(child)
    }
    const hit = raycaster.intersectObjects(meshes, false)[0]
    if (!hit?.face) return undefined
    const which = (hit.object as Mesh).geometry.getAttribute("which")
    const buildings = (hit.object.userData as { buildings?: ReadonlyArray<Building> }).buildings
    const building = buildings?.[Math.round(which.getX(hit.face.a))]
    return building ? { building, point: hit.point } : undefined
  }

  /** Per frame: frustum, selection, building, eviction, and the sky and ocean following the camera. */
  update(camera: Camera, budgetMs = 5) {
    this.frame++
    const started = performance.now()
    camera.updateMatrixWorld()
    this.eye.setFromMatrixPosition(camera.matrixWorld)
    this.viewProjection.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse)
    this.frustum.setFromProjectionMatrix(this.viewProjection)
    // Build what arrived, nearest first, within the budget.
    this.arrived.sort((a, b) => this.distanceTo(a.node, this.eye) - this.distanceTo(b.node, this.eye))
    while (this.arrived.length > 0 && performance.now() - started < budgetMs) {
      const { node, tile } = this.arrived.shift()!
      this.build(node, tile)
    }
    this.wanted = new Set()
    const draw = new Set<Node>()
    const features = new Set<Node>()
    for (const key of this.manifest.tiles[0] ?? []) {
      const [, rest] = key.split("/") as [string, string]
      const [c, r] = rest.split("_").map(Number) as [number, number]
      const root = this.node(0, c, r)
      if (root) this.visit(root, this.eye, draw, features, false)
    }
    this.queue.prune(new Set([...this.wanted, ...this.prefetched()]))
    let buildings = 0
    for (const node of this.nodes.values()) {
      const shown = draw.has(node)
      if (node.terrain) node.terrain.visible = shown
      if (node.features) {
        node.features.visible = features.has(node)
        if (node.features.visible) buildings += node.tile?.buildings.length ?? 0
      }
      if (shown) node.lastDrawn = this.frame
      if (node.level === MAX_LEVEL && shown && !node.plants && node.tile) this.grow(node)
      if (node.plants) node.plants.visible = shown && this.distanceTo(node, this.eye) < 1400
    }
    if (!this.firstDrawn && draw.size > 0 && this.arrived.length === 0) {
      this.firstDrawn = true
      this.onFirstDraw?.()
    }
    if (this.frame % 60 === 0) this.evict()
    // Sky and ocean follow the camera.
    const far = (camera as PerspectiveCamera).far ?? 200000
    this.sky.position.copy(this.eye)
    this.sky.scale.setScalar(far * 0.9)
    this.ocean.position.set(this.eye.x, -0.35, this.eye.z)
    this.ocean.scale.setScalar(far * 0.9)
    this.stats = {
      drawn: draw.size,
      ready: [...this.nodes.values()].filter((n) => n.state === "ready").length,
      pending: this.queue.pending + this.arrived.length,
      bytes: this.queue.bytes,
      loaded: this.queue.loaded,
      buildings
    }
  }

  private prefetchedKeys = new Set<string>()
  private prefetchedAt = 0
  private prefetching = false
  /** Tiles asked for by a fly-to stay wanted for a few seconds while the camera travels. */
  private prefetched() {
    if (performance.now() - this.prefetchedAt > 5000) this.prefetchedKeys.clear()
    return this.prefetchedKeys
  }

  private build(node: Node, tile: Tile) {
    node.tile = tile
    node.state = "ready"
    const [, minY] = [0, tile.minHeight]
    node.box.min.y = Math.min(minY, 0) - 10
    node.box.max.y = Math.max(tile.maxHeight, 0) + 10 + Math.max(0, ...tile.buildings.map((b) => b.height))
    const terrain = new Mesh(terrainGeometry(tile), this.materials.terrain)
    terrain.matrixAutoUpdate = false
    terrain.visible = false
    terrain.name = `terrain ${node.key}`
    node.terrain = terrain
    this.tiles.add(terrain)
    if (tile.roads.length > 0 || tile.buildings.length > 0) {
      const features = new Group()
      features.name = `features ${node.key}`
      features.visible = false
      features.matrixAutoUpdate = false
      const roads = roadGeometry(tile, (x, y) => heightAtTile(tile, x, y))
      if (roads) {
        const mesh = new Mesh(roads, this.materials.road)
        mesh.matrixAutoUpdate = false
        mesh.renderOrder = 1
        features.add(mesh)
      }
      if (tile.buildings.length > 0) {
        const mesh = new Mesh(buildingGeometry(tile.buildings), this.materials.building)
        mesh.matrixAutoUpdate = false
        mesh.name = "buildings"
        mesh.userData = { buildings: tile.buildings }
        features.add(mesh)
      }
      node.features = features
      this.tiles.add(features)
    }
  }

  /** Trees and palms for a level-3 tile, placed around its parent's roads and buildings. */
  private grow(node: Node) {
    const tile = node.tile!
    const parent = this.nodes.get(`2/${node.col >> 1}_${node.row >> 1}`)
    const { blocked } = occupancy(tile, parent?.tile ? [parent.tile] : [])
    const { palms, trees } = plants(tile, blocked)
    const group = new Group()
    group.name = `plants ${node.key}`
    group.matrixAutoUpdate = false
    for (const [list, geometry] of [[palms, this.palm], [trees, this.tree]] as const) {
      if (list.length === 0) continue
      const mesh = new InstancedMesh(geometry, this.materials.plant, list.length)
      mesh.instanceMatrix.array.set(plantMatrices(list))
      mesh.instanceMatrix.needsUpdate = true
      mesh.matrixAutoUpdate = false
      mesh.computeBoundingSphere()
      group.add(mesh)
    }
    node.plants = group
    this.tiles.add(group)
  }

  /** Frees tiles not drawn for a while, beyond a budget. */
  private evict(limit = 320) {
    const ready = [...this.nodes.values()].filter((n) => n.state === "ready" && n.level > 0)
    if (ready.length <= limit) return
    ready.sort((a, b) => a.lastDrawn - b.lastDrawn)
    for (const node of ready.slice(0, ready.length - limit)) {
      if (node.lastDrawn > this.frame - 120) break
      for (const object of [node.terrain, node.features, node.plants]) {
        if (!object) continue
        this.tiles.remove(object)
        object.traverse((o) => {
          if (o instanceof Mesh && o.geometry !== this.palm && o.geometry !== this.tree) o.geometry.dispose()
          if (o instanceof InstancedMesh) o.dispose()
        })
      }
      delete node.terrain
      delete node.features
      delete node.plants
      delete node.tile
      node.state = "idle"
    }
  }
}
