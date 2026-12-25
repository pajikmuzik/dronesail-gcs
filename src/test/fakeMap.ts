/** Enough of a MapLibre map for the layers: what is on it can be looked at. */
export class FakeMap {
  sources = new Map<string, unknown>()
  layers = new Map<string, Record<string, unknown>>()
  handlers = new Map<string, (() => void)[]>()
  camera: unknown = { center: { lng: 1, lat: 2 }, zoom: 3, bearing: 4, pitch: 5 }
  fitted = 0
  readonly container = document.createElement('div')

  getContainer() {
    return this.container
  }
  addSource(id: string, source: { data: unknown }) {
    const entry = { data: source.data, setData: (data: unknown) => (entry.data = data) }
    this.sources.set(id, entry)
  }
  getSource(id: string) {
    return this.sources.get(id)
  }
  removeSource(id: string) {
    this.sources.delete(id)
  }
  addLayer(layer: { id: string }, before?: string) {
    if (!before) {
      this.layers.set(layer.id, { ...layer })
      return
    }
    const all = [...this.layers]
    const at = all.findIndex(([id]) => id === before)
    all.splice(at, 0, [layer.id, { ...layer }])
    this.layers = new Map(all)
  }
  getLayersOrder() {
    return [...this.layers.keys()]
  }
  getLayer(id: string) {
    return this.layers.get(id)
  }
  removeLayer(id: string) {
    this.layers.delete(id)
  }
  setLayoutProperty(id: string, name: string, value: unknown) {
    this.layers.get(id)![name] = value
  }
  paint: [string, string, unknown][] = []
  setPaintProperty(id: string, name: string, value: unknown) {
    this.paint.push([id, name, value])
  }
  on(event: string, handler: () => void) {
    this.handlers.set(event, [...(this.handlers.get(event) ?? []), handler])
  }
  once(event: string, handler: () => void) {
    this.on(event, handler)
  }
  off(event: string, handler: () => void) {
    this.handlers.set(
      event,
      (this.handlers.get(event) ?? []).filter((h) => h !== handler),
    )
  }
  /** Runs and forgets the handlers of an event. */
  emit(event: string) {
    const handlers = this.handlers.get(event) ?? []
    this.handlers.delete(event)
    handlers.forEach((h) => h())
  }
  turnable = true
  dragRotate = { enable: () => (this.turnable = true), disable: () => (this.turnable = false) }
  touchPitch = { enable() {}, disable() {} }
  keyboard = { enableRotation() {}, disableRotation() {} }
  touchZoomRotate = { enableRotation() {}, disableRotation() {} }
  /** One pixel is a hundredth of a degree. */
  unproject([x, y]: [number, number]) {
    return { lng: 16 + x / 100, lat: 50 - y / 100 }
  }
  /** The other way round; `dist` as MapLibre's Point has it. */
  project(at: [number, number] | { lng: number; lat: number }) {
    const [lng, lat] = Array.isArray(at) ? at : [at.lng, at.lat]
    const [x, y] = [(lng - 16) * 100, (50 - lat) * 100]
    return { x, y, dist: (p: { x: number; y: number }) => Math.hypot(p.x - x, p.y - y) }
  }
  resize() {}
  getCenter() {
    return (this.camera as { center: unknown }).center
  }
  getZoom() {
    return 3
  }
  getBearing() {
    return 4
  }
  getPitch() {
    return 5
  }
  getBounds() {
    return { contains: () => true }
  }
  isMoving() {
    return false
  }
  fitBounds() {
    this.fitted++
    this.camera = 'the track'
  }
  jumpTo(camera: unknown) {
    this.camera = camera
  }
  easeTo() {}
  panTo() {}
}

/** Puts its element into the map's container, as the real one does. */
export class FakeMarker {
  rotation = 0
  private readonly element: HTMLElement
  constructor(options: { element: HTMLElement }) {
    this.element = options.element
  }
  setLngLat() {
    return this
  }
  addTo(map: FakeMap) {
    map.container.append(this.element)
    return this
  }
  setRotation(degrees: number) {
    this.element.dataset.rotation = String(degrees)
    return this
  }
  getElement() {
    return this.element
  }
  remove() {
    this.element.remove()
    return this
  }
}
