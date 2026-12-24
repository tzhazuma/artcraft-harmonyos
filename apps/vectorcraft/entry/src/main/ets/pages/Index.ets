import vc from 'libvectorcraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
  craft_libs_rev: string;
  crates: string[];
}

interface ParamMeta {
  name: string;
  min: number;
  max: number;
  step: number;
  def: number;
}

interface ShapeMeta {
  kind: string;
  label: string;
  params: ParamMeta[];
}

interface Bounds {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  width: number;
  height: number;
}

interface VecView {
  ok: boolean;
  error?: string;
  label: string;
  svg: string;
  subpaths: number[][][];
  subpath_count: number;
  closed: boolean;
  anchors: number;
  bounds: Bounds | null;
  area: number | null;
  length: number;
  flattened_points: number;
}

interface Nearest {
  subpath: number;
  segment: number;
  t: number;
  point: number[];
  distance: number;
}

interface HitView {
  ok: boolean;
  error?: string;
  nearest: Nearest | null;
  inside: boolean | null;
  outline_distance: number | null;
}

function P(name: string, min: number, max: number, step: number, def: number): ParamMeta {
  const m: ParamMeta = { name: name, min: min, max: max, step: step, def: def };
  return m;
}

const SHAPES: ShapeMeta[] = [
  { kind: 'rect', label: 'Rectangle', params: [P('x', -40, 140, 1, 40), P('y', -30, 110, 1, 40), P('w', 20, 240, 1, 160), P('h', 20, 200, 1, 110)] },
  {
    kind: 'rounded', label: 'Rounded', params: [
      P('x', -40, 140, 1, 40), P('y', -30, 110, 1, 40), P('w', 20, 240, 1, 160), P('h', 20, 200, 1, 110), P('radius', 0, 80, 1, 28)
    ]
  },
  { kind: 'ellipse', label: 'Ellipse', params: [P('x', -40, 140, 1, 50), P('y', -30, 110, 1, 45), P('w', 20, 240, 1, 150), P('h', 20, 200, 1, 110)] },
  {
    kind: 'polygon', label: 'Polygon', params: [
      P('cx', 40, 280, 1, 155), P('cy', 40, 200, 1, 118), P('radius', 20, 140, 1, 80), P('sides', 3, 12, 1, 5), P('rotation', -180, 180, 1, 0)
    ]
  },
  {
    kind: 'star', label: 'Star', params: [
      P('cx', 40, 280, 1, 155), P('cy', 40, 200, 1, 118), P('r1', 20, 140, 1, 90), P('r2', 5, 110, 1, 42), P('points', 3, 12, 1, 5),
      P('rotation', -180, 180, 1, 0)
    ]
  },
  {
    kind: 'spiral', label: 'Spiral', params: [
      P('cx', 40, 280, 1, 155), P('cy', 40, 200, 1, 118), P('radius', 20, 140, 1, 92), P('decay', -60, 70, 1, 12), P('segments', 8, 96, 4, 48)
    ]
  },
  { kind: 'line', label: 'Line', params: [P('x1', 0, 320, 1, 30), P('y1', 0, 230, 1, 195), P('x2', 0, 320, 1, 290), P('y2', 0, 230, 1, 40)] }
];

const BOOL_OPS: string[] = ['union', 'intersect', 'difference', 'xor'];
const EFFECTS: string[] = ['none', 'offset', 'outline', 'simplify'];
const JOINS: string[] = ['round', 'miter', 'bevel'];
const CAPS: string[] = ['round', 'square', 'butt'];

function shapeMeta(kind: string): ShapeMeta {
  for (let i = 0; i < SHAPES.length; i++) {
    if (SHAPES[i].kind === kind) {
      return SHAPES[i];
    }
  }
  return SHAPES[0];
}

function defaultsFor(kind: string): number[] {
  const meta = shapeMeta(kind);
  const out: number[] = [];
  for (let i = 0; i < meta.params.length; i++) {
    out.push(meta.params[i].def);
  }
  return out;
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State status: string = '';
  @State kind: string = 'star';
  @State p: number[] = defaultsFor('star');
  @State tx: number = 0;
  @State ty: number = 0;
  @State rot: number = 0;
  @State sx: number = 1;
  @State sy: number = 1;
  @State useBool: boolean = true;
  @State boolIdx: number = 0;
  @State effectIdx: number = 0;
  @State joinIdx: number = 0;
  @State capIdx: number = 0;
  @State delta: number = 12;
  @State strokeWidth: number = 8;
  @State tolerance: number = 2;
  @State partnerX: number = 45;
  @State partnerY: number = 15;

  @State infoLine: string = '';
  @State svgLine: string = '';
  @State hitLine: string = 'Tap the canvas to hit-test (PathData::nearest / fill_contains)';
  @State hitX: number = -1;
  @State hitY: number = -1;
  @State anchorLine: string = '';

  private canvasReady: boolean = false;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);
  private subpaths: number[][][] = [];
  private subClosed: boolean = false;
  private outlines: number[][][] = [];
  private hasView: boolean = false;

  aboutToAppear(): void {
    try {
      const v = JSON.parse(vc.version()) as VersionInfo;
      this.versionLine = `${v.bridge} ${v.version} · upstream ${v.upstream_tag} · kernel ${v.crates.join(' + ')} @ craft-libs ${v.craft_libs_rev.substring(0, 10)}`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    this.render();
  }

  specJson(which: string): string {
    const v = this.p;
    let base = '';
    if (this.kind === 'rect') {
      base = `"kind":"rect","x":${v[0]},"y":${v[1]},"w":${v[2]},"h":${v[3]}`;
    } else if (this.kind === 'rounded') {
      base = `"kind":"rounded","x":${v[0]},"y":${v[1]},"w":${v[2]},"h":${v[3]},"radius":${v[4]}`;
    } else if (this.kind === 'ellipse') {
      base = `"kind":"ellipse","x":${v[0]},"y":${v[1]},"w":${v[2]},"h":${v[3]}`;
    } else if (this.kind === 'polygon') {
      base = `"kind":"polygon","cx":${v[0]},"cy":${v[1]},"radius":${v[2]},"sides":${Math.round(v[3])},"rotation":${v[4]}`;
    } else if (this.kind === 'star') {
      base = `"kind":"star","cx":${v[0]},"cy":${v[1]},"r1":${v[2]},"r2":${Math.min(v[3], v[2])},"points":${Math.round(v[4])},"rotation":${v[5]}`;
    } else if (this.kind === 'spiral') {
      base = `"kind":"spiral","cx":${v[0]},"cy":${v[1]},"radius":${v[2]},"decay":${v[3]},"segments":${Math.round(v[4])},"clockwise":true`;
    } else {
      base = `"kind":"line","x1":${v[0]},"y1":${v[1]},"x2":${v[2]},"y2":${v[3]}`;
    }
    if (which === 'a') {
      return `{${base},"tx":${this.tx},"ty":${this.ty},"rot":${this.rot},"sx":${this.sx},"sy":${this.sy}}`;
    }
    return `{"kind":"ellipse","x":130,"y":55,"w":150,"h":130,"tx":${this.partnerX},"ty":${this.partnerY},"rot":0,"sx":1,"sy":1}`;
  }

  applyView(raw: string): VecView {
    const view = JSON.parse(raw) as VecView;
    if (!view.ok) {
      this.status = 'error: ' + (view.error !== undefined ? view.error : '?');
      return view;
    }
    this.subpaths = view.subpaths;
    this.subClosed = view.closed;
    this.hasView = true;
    const b = view.bounds;
    let boundsText = 'none';
    if (b !== null) {
      boundsText = `${b.width}×${b.height} @ (${b.x0}, ${b.y0})`;
    }
    this.infoLine = `${view.label} · anchors ${view.anchors} · subpaths ${view.subpath_count} · area ${view.area !== null ? view.area : 'n/a'} · length ${view.length} · bounds ${boundsText} · flattened ${view.flattened_points}`;
    const svg = view.svg;
    this.svgLine = svg.length > 130 ? svg.substring(0, 130) + '…' : svg;
    return view;
  }

  render(): void {
    try {
      const a = this.specJson('a');
      if (this.useBool) {
        const b = this.specJson('b');
        const op = BOOL_OPS[this.boolIdx];
        this.status = `craft_pathops::boolean(${op}) on A (${this.kind}) and B (ellipse partner)`;
        const v = this.applyView(vc.boolean(a, b, op));
        if (v.ok) {
          // also draw the two source outlines in grey
          const va = JSON.parse(vc.build(a)) as VecView;
          const vb = JSON.parse(vc.build(b)) as VecView;
          const outs: number[][][] = [];
          if (va.ok) {
            for (let i = 0; i < va.subpaths.length; i++) {
              outs.push(va.subpaths[i]);
            }
          }
          if (vb.ok) {
            for (let i = 0; i < vb.subpaths.length; i++) {
              outs.push(vb.subpaths[i]);
            }
          }
          this.outlines = outs;
          this.anchorLine = `inputs: A ${va.anchors} anchors / B ${vb.anchors} anchors`;
        }
      } else {
        const eff = EFFECTS[this.effectIdx];
        if (eff === 'offset') {
          this.status = `craft_pathops::offset_path(delta=${this.delta}, join=${JOINS[this.joinIdx]})`;
          const v = this.applyView(vc.offset(a, this.delta, JOINS[this.joinIdx]));
          if (v.ok) {
            this.outlines = this.buildOutlines(a);
          }
        } else if (eff === 'outline') {
          this.status = `craft_pathops::outline_stroke(width=${this.strokeWidth}, cap=${CAPS[this.capIdx]}, join=${JOINS[this.joinIdx]})`;
          const v = this.applyView(vc.outline(a, this.strokeWidth, CAPS[this.capIdx], JOINS[this.joinIdx]));
          if (v.ok) {
            this.outlines = this.buildOutlines(a);
          }
        } else if (eff === 'simplify') {
          this.status = `craft_pathops::simplify(tolerance=${this.tolerance})`;
          const v = this.applyView(vc.simplify(a, this.tolerance));
          if (v.ok) {
            this.anchorLine = `simplified from ${this.kind} (shop path simplify)`;
            this.outlines = [];
          }
        } else {
          this.status = `craft_geom shape generator + Affine transform (translate/rotate/scale)`;
          this.applyView(vc.build(a));
          this.outlines = [];
        }
      }
      this.anchorLine = this.anchorLine.length > 0 ? this.anchorLine : '';
      this.draw();
    } catch (e) {
      this.status = 'NAPI render failed';
    }
  }

  buildOutlines(a: string): number[][][] {
    const outs: number[][][] = [];
    try {
      const va = JSON.parse(vc.build(a)) as VecView;
      if (va.ok) {
        for (let i = 0; i < va.subpaths.length; i++) {
          outs.push(va.subpaths[i]);
        }
      }
    } catch (e) {
      // ignore outline failure
    }
    return outs;
  }

  selectKind(kind: string): void {
    this.kind = kind;
    this.p = defaultsFor(kind);
    this.render();
  }

  updateParam(j: number, v: number): void {
    const next = this.p.slice();
    next[j] = v;
    this.p = next;
    this.render();
  }

  cycleBool(): void {
    this.useBool = true;
    this.boolIdx = (this.boolIdx + 1) % BOOL_OPS.length;
    this.render();
  }

  cycleEffect(): void {
    this.effectIdx = (this.effectIdx + 1) % EFFECTS.length;
    this.render();
  }

  cycleJoin(): void {
    this.joinIdx = (this.joinIdx + 1) % JOINS.length;
    this.render();
  }

  cycleCap(): void {
    this.capIdx = (this.capIdx + 1) % CAPS.length;
    this.render();
  }

  hitAt(x: number, y: number): void {
    try {
      const a = this.specJson('a');
      const h = JSON.parse(vc.hit(a, x, y)) as HitView;
      if (!h.ok) {
        this.hitLine = 'hit error: ' + (h.error !== undefined ? h.error : '?');
        return;
      }
      this.hitX = x;
      this.hitY = y;
      const n = h.nearest;
      let near = 'none';
      if (n !== null) {
        near = `segment ${n.segment} of subpath ${n.subpath} at t=${n.t} → (${n.point[0]}, ${n.point[1]}), distance ${n.distance}`;
      }
      const inside = h.inside === null ? 'open path (n/a)' : (h.inside ? 'inside' : 'outside');
      this.hitLine = `point (${x.toFixed(1)}, ${y.toFixed(1)}) · ${inside} · outline distance ${h.outline_distance !== null ? h.outline_distance : 'n/a'} · nearest ${near}`;
      this.draw();
    } catch (e) {
      this.hitLine = 'NAPI hit failed';
    }
  }

  strokeSubpaths(target: CanvasRenderingContext2D, paths: number[][][], fill: boolean): void {
    for (let s = 0; s < paths.length; s++) {
      const pts = paths[s];
      if (pts.length < 2) {
        continue;
      }
      target.beginPath();
      target.moveTo(pts[0][0], pts[0][1]);
      for (let i = 1; i < pts.length; i++) {
        target.lineTo(pts[i][0], pts[i][1]);
      }
      if (this.subClosed) {
        target.closePath();
      }
      if (fill) {
        target.fill();
      }
      target.stroke();
    }
  }

  draw(): void {
    if (!this.canvasReady) {
      return;
    }
    try {
      const c = this.ctx;
      const w = c.width;
      const h = c.height;
      c.clearRect(0, 0, w, h);
      c.fillStyle = '#0b1220';
      c.fillRect(0, 0, w, h);
      // grid
      c.strokeStyle = '#1e293b';
      c.lineWidth = 1;
      for (let gx = 0; gx <= w; gx = gx + 40) {
        c.beginPath();
        c.moveTo(gx, 0);
        c.lineTo(gx, h);
        c.stroke();
      }
      for (let gy = 0; gy <= h; gy = gy + 40) {
        c.beginPath();
        c.moveTo(0, gy);
        c.lineTo(w, gy);
        c.stroke();
      }
      // source outlines (A / B inputs)
      c.strokeStyle = '#64748b';
      c.lineWidth = 1;
      c.setLineDash([4, 4]);
      this.strokeSubpaths(c, this.outlines, false);
      c.setLineDash([]);
      // result
      if (this.hasView) {
        c.fillStyle = 'rgba(56, 189, 248, 0.28)';
        c.strokeStyle = '#38bdf8';
        c.lineWidth = 2;
        if (this.subClosed) {
          this.strokeSubpaths(c, this.subpaths, true);
        } else {
          c.strokeStyle = '#f472b6';
          this.strokeSubpaths(c, this.subpaths, false);
        }
      }
      // hit marker
      if (this.hitX >= 0 && this.hitY >= 0) {
        c.fillStyle = '#facc15';
        c.beginPath();
        c.arc(this.hitX, this.hitY, 4, 0, Math.PI * 2);
        c.fill();
      }
    } catch (e) {
      // canvas not ready
    }
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('VectorCraft Core')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text(this.versionLine)
          .fontSize(10)
          .fontColor('#555555')
          .width('100%')

        // interactive canvas: shapes drawn by Rust flatten output, tap to hit-test
        Canvas(this.ctx)
          .width(330)
          .height(230)
          .backgroundColor('#0b1220')
          .borderRadius(6)
          .onReady(() => {
            this.canvasReady = true;
            this.draw();
          })
          .onTouch((event: TouchEvent) => {
            if (event.type === TouchType.Down && event.touches.length > 0) {
              this.hitAt(event.touches[0].x, event.touches[0].y);
            }
          })

        Text(this.infoLine).fontSize(11).fontColor('#0f172a').width('100%')
        Text(this.anchorLine).fontSize(10).fontColor('#7c3aed').width('100%')
        Text(this.hitLine).fontSize(11).fontColor('#92400e').width('100%')
        Text(this.status).fontSize(11).fontColor('#1d4ed8').width('100%')

        // shape list (chips)
        Text('Shape (craft_geom::shapes generator)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(SHAPES, (s: ShapeMeta) => {
            Button(s.label).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.kind === s.kind && !this.useBool ? '#2563eb' : '#64748b')
              .onClick(() => {
                this.useBool = false;
                if (this.effectIdx !== 0) {
                  this.effectIdx = 0;
                }
                this.selectKind(s.kind);
              })
          }, (s: ShapeMeta) => s.kind)
        }.width('100%')

        // shape parameters
        ForEach(shapeMeta(this.kind).params, (pm: ParamMeta, j: number) => {
          Row({ space: 6 }) {
            Text(pm.name).fontSize(11).fontColor('#334155').width(64)
            Slider({ value: this.p[j], min: pm.min, max: pm.max, step: pm.step, style: SliderStyle.OutSet })
              .layoutWeight(1)
              .onChange((v: number) => { this.updateParam(j, v); })
            Text(this.p[j].toFixed(pm.step < 1 ? 2 : 0)).fontSize(11).fontColor('#0f172a').width(40)
          }.width('100%')
        }, (pm: ParamMeta, j: number) => `${this.kind}-${pm.name}`)

        // transform sliders (Affine translate / rotate / non-uniform scale)
        Text('Transform (kurbo::Affine applied by PathData::transform)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Row({ space: 6 }) {
          Text('tx').fontSize(11).width(24)
          Slider({ value: this.tx, min: -200, max: 200, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.tx = v; this.render(); })
          Text(this.tx.toFixed(0)).fontSize(11).width(36)
        }.width('100%')
        Row({ space: 6 }) {
          Text('ty').fontSize(11).width(24)
          Slider({ value: this.ty, min: -160, max: 160, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.ty = v; this.render(); })
          Text(this.ty.toFixed(0)).fontSize(11).width(36)
        }.width('100%')
        Row({ space: 6 }) {
          Text('rot').fontSize(11).width(28)
          Slider({ value: this.rot, min: -180, max: 180, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.rot = v; this.render(); })
          Text(this.rot.toFixed(0) + '°').fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('sx').fontSize(11).width(24)
          Slider({ value: this.sx, min: 0.2, max: 2.5, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.sx = v; this.render(); })
          Text(this.sx.toFixed(2)).fontSize(11).width(36)
        }.width('100%')
        Row({ space: 6 }) {
          Text('sy').fontSize(11).width(24)
          Slider({ value: this.sy, min: 0.2, max: 2.5, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.sy = v; this.render(); })
          Text(this.sy.toFixed(2)).fontSize(11).width(36)
        }.width('100%')

        // boolean / effects
        Text('Boolean & path operations (craft_pathops)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          Button(`A ${this.useBool ? '∪/∩/−/⊕' : '…'} B: ${BOOL_OPS[this.boolIdx]}`)
            .fontSize(11).height(28).margin({ right: 6, bottom: 4 })
            .backgroundColor(this.useBool ? '#7c3aed' : '#9ca3af')
            .onClick(() => { this.cycleBool(); })
          Button('Shape only').fontSize(11).height(28).margin({ right: 6, bottom: 4 })
            .backgroundColor(this.useBool ? '#9ca3af' : '#7c3aed')
            .onClick(() => { this.useBool = false; this.render(); })
          Button(`effect: ${EFFECTS[this.effectIdx]}`).fontSize(11).height(28).margin({ right: 6, bottom: 4 })
            .backgroundColor(this.effectIdx > 0 ? '#0f766e' : '#9ca3af')
            .onClick(() => { this.useBool = false; this.cycleEffect(); })
          Button(`join: ${JOINS[this.joinIdx]}`).fontSize(11).height(28).margin({ right: 6, bottom: 4 })
            .backgroundColor('#64748b')
            .onClick(() => { this.cycleJoin(); })
          Button(`cap: ${CAPS[this.capIdx]}`).fontSize(11).height(28).margin({ right: 6, bottom: 4 })
            .backgroundColor('#64748b')
            .onClick(() => { this.cycleCap(); })
        }.width('100%')

        if (this.useBool) {
          Row({ space: 6 }) {
            Text('B bx').fontSize(11).width(40)
            Slider({ value: this.partnerX, min: -120, max: 120, step: 1 }).layoutWeight(1)
              .onChange((v: number) => { this.partnerX = v; this.render(); })
            Text(this.partnerX.toFixed(0)).fontSize(11).width(36)
          }.width('100%')
          Row({ space: 6 }) {
            Text('B by').fontSize(11).width(40)
            Slider({ value: this.partnerY, min: -100, max: 100, step: 1 }).layoutWeight(1)
              .onChange((v: number) => { this.partnerY = v; this.render(); })
            Text(this.partnerY.toFixed(0)).fontSize(11).width(36)
          }.width('100%')
        }
        if (this.effectIdx === 1 && !this.useBool) {
          Row({ space: 6 }) {
            Text('delta').fontSize(11).width(40)
            Slider({ value: this.delta, min: -60, max: 60, step: 1 }).layoutWeight(1)
              .onChange((v: number) => { this.delta = v; this.render(); })
            Text(this.delta.toFixed(0)).fontSize(11).width(36)
          }.width('100%')
        }
        if (this.effectIdx === 2 && !this.useBool) {
          Row({ space: 6 }) {
            Text('width').fontSize(11).width(40)
            Slider({ value: this.strokeWidth, min: 1, max: 40, step: 1 }).layoutWeight(1)
              .onChange((v: number) => { this.strokeWidth = v; this.render(); })
            Text(this.strokeWidth.toFixed(0)).fontSize(11).width(36)
          }.width('100%')
        }
        if (this.effectIdx === 3 && !this.useBool) {
          Row({ space: 6 }) {
            Text('tol').fontSize(11).width(40)
            Slider({ value: this.tolerance, min: 0, max: 10, step: 0.25 }).layoutWeight(1)
              .onChange((v: number) => { this.tolerance = v; this.render(); })
            Text(this.tolerance.toFixed(2)).fontSize(11).width(36)
          }.width('100%')
        }

        Text('SVG path from kurbo::BezPath::to_svg (PathData::to_bezpath):').fontSize(11).fontColor('#374151').width('100%')
        Text(this.svgLine).fontSize(10).fontColor('#0f172a').width('100%')
          .padding(6).backgroundColor('#f1f5f9').borderRadius(6)

        Text('Limitation: this page compiles the VectorCraft path kernel crates (craft-geom + craft-pathops) from craft-libs; the vectorcraft-doc / vectorcraft-engine / egui desktop layers are not included. Not yet run on a physical HarmonyOS device.')
          .fontSize(11).fontColor('#6b7280').width('100%')
      }
      .padding(16)
      .width('100%')
    }
    .width('100%')
    .height('100%')
    .backgroundColor('#ffffff')
  }
}
