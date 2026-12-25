import core from 'libanicraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
  crates: string[];
  core: string;
}

interface ScenarioMeta {
  id: string;
  name: string;
  desc: string;
}

interface EaseMeta {
  name: string;
  label: string;
}

interface TemplateMeta {
  id: string;
  name: string;
  category: string;
  description: string;
}

interface Catalog {
  ok: boolean;
  scenarios: ScenarioMeta[];
  eases: EaseMeta[];
  templates: TemplateMeta[];
}

interface StopOut {
  o: number;
  c: string;
  a: number;
}

interface PaintOut {
  kind: string;
  color?: string;
  alpha?: number;
  x0?: number;
  y0?: number;
  x1?: number;
  y1?: number;
  cx?: number;
  cy?: number;
  r?: number;
  stops?: StopOut[];
}

interface PolyOut {
  pts: number[];
  closed: boolean;
}

interface StrokeOut {
  color: string;
  alpha: number;
  width: number;
}

interface ItemOut {
  polys: PolyOut[];
  fill?: PaintOut;
  stroke?: StrokeOut;
  layer: number;
  element: number;
}

interface KeyRange {
  start: number;
  end: number;
  label: string;
  tween: boolean;
}

interface LayerOut {
  name: string;
  color: string;
  visible: boolean;
  locked: boolean;
  keys: KeyRange[];
}

interface StageOut {
  w: number;
  h: number;
  background: string;
}

interface SceneOut {
  ok: boolean;
  error?: string;
  doc: string;
  frame: number;
  frame_count: number;
  fps: number;
  stage: StageOut;
  left_out: boolean;
  skipped_items: number;
  items: ItemOut[];
  layers: LayerOut[];
}

interface EaseOut {
  ok: boolean;
  name: string;
  label: string;
  at: number;
  samples: number[][];
}

interface KeyPose {
  frame: number;
  x: number;
  y: number;
  rot: number;
  sx: number;
  sy: number;
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State status: string = '';
  @State infoLine: string = '';
  @State layerLine: string = '';
  @State curveLine: string = '';
  @State scenarios: ScenarioMeta[] = [];
  @State docIdx: number = 0;
  @State eases: EaseMeta[] = [];
  @State easingName: string = 'QuadInOut';
  @State useBezier: boolean = false;
  @State bzX1: number = 0.25;
  @State bzY1: number = 0.1;
  @State bzX2: number = 0.25;
  @State bzY2: number = 1.0;
  @State frame: number = 0;
  @State frameCount: number = 48;
  @State playing: boolean = false;
  @State keys: KeyPose[] = [];
  @State keyIdx: number = 0;
  @State radius: number = 42;
  @State hasResult: boolean = false;

  private items: ItemOut[] = [];
  private layers: LayerOut[] = [];
  private stage: StageOut = { w: 1280, h: 720, background: '#ffffff' };
  private canvasReady: boolean = false;
  private curveReady: boolean = false;
  private timerId: number = -1;
  private cw: number = 336;
  private chh: number = 189;
  private ew: number = 320;
  private eh: number = 120;
  private easeSamples: number[][] = [];
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);
  private cSettings: RenderingContextSettings = new RenderingContextSettings(true);
  private cctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.cSettings);

  aboutToAppear(): void {
    try {
      const v = JSON.parse(core.version()) as VersionInfo;
      this.versionLine = `${v.bridge} ${v.version} · upstream ${v.upstream_tag} (${v.upstream_commit.slice(0, 12)}) · ${v.crates.join(', ')}`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    try {
      const c = JSON.parse(core.catalog()) as Catalog;
      this.scenarios = c.scenarios;
      this.eases = c.eases;
    } catch (e) {
      this.status = 'catalog query failed';
    }
    this.keys = [
      { frame: 0, x: 160, y: 380, rot: 0, sx: 1, sy: 1 },
      { frame: 12, x: 480, y: 340, rot: 30, sx: 1.1, sy: 0.9 },
      { frame: 24, x: 800, y: 380, rot: 0, sx: 1, sy: 1 }
    ];
    this.fetchEasing();
    this.render();
  }

  aboutToDisappear(): void {
    this.stopPlay();
  }

  easingJson(): string {
    if (this.useBezier) {
      return `{"bezier":[${this.bzX1.toFixed(3)},${this.bzY1.toFixed(3)},${this.bzX2.toFixed(3)},${this.bzY2.toFixed(3)}],"samples":64}`;
    }
    return `{"easing":"${this.easingName}","samples":64}`;
  }

  keysJson(): string {
    const parts: string[] = [];
    for (let i = 0; i < this.keys.length; i++) {
      const k = this.keys[i];
      parts.push(`{"frame":${k.frame.toFixed(0)},"x":${k.x.toFixed(1)},"y":${k.y.toFixed(1)},"rot":${k.rot.toFixed(1)},"sx":${k.sx.toFixed(3)},"sy":${k.sy.toFixed(3)}}`);
    }
    return '[' + parts.join(',') + ']';
  }

  sceneJson(): string {
    const sc = this.scenarios.length > 0 ? this.scenarios[this.docIdx % this.scenarios.length] : undefined;
    const id = sc !== undefined ? sc.id : 'demo';
    if (id === 'editable') {
      const bez = this.useBezier ? `,"bezier":[${this.bzX1.toFixed(3)},${this.bzY1.toFixed(3)},${this.bzX2.toFixed(3)},${this.bzY2.toFixed(3)}]` : `,"easing":"${this.easingName}"`;
      return `{"doc":"editable","frame":${this.frame.toFixed(0)}${bez},"radius":${this.radius.toFixed(1)},"keys":${this.keysJson()}}`;
    }
    return `{"doc":"${id}","frame":${this.frame.toFixed(0)}}`;
  }

  fetchEasing(): void {
    try {
      const r = JSON.parse(core.easing(this.easingJson())) as EaseOut;
      if (!r.ok) {
        this.status = 'easing error';
        return;
      }
      this.easeSamples = r.samples;
      this.curveLine = `${r.label} (${r.name}) · ease(0.5)=${r.at}`;
      this.drawCurve();
    } catch (e) {
      this.curveLine = 'easing query failed';
    }
  }

  render(): void {
    try {
      const r = JSON.parse(core.scene(this.sceneJson())) as SceneOut;
      if (!r.ok) {
        this.status = 'scene error: ' + (r.error !== undefined ? r.error : '?');
        return;
      }
      const prevCount = this.frameCount;
      this.items = r.items;
      this.layers = r.layers;
      this.stage = r.stage;
      this.frameCount = Math.max(1, r.frame_count);
      if (prevCount !== this.frameCount && this.frame >= this.frameCount) {
        this.frame = this.frameCount - 1;
      }
      this.hasResult = true;
      this.infoLine = `${r.doc} · frame ${r.frame}/${r.frameCount - 1} @ ${r.fps} fps · stage ${r.stage.w}×${r.stage.h} · ${r.items.length} display items` +
        (r.left_out ? ' · LEFT OUT (work budget)' : '');
      const ls: string[] = [];
      for (let i = 0; i < r.layers.length; i++) {
        const l = r.layers[i];
        const ks: string[] = [];
        for (let j = 0; j < l.keys.length; j++) {
          ks.push(`${l.keys[j].start}-${l.keys[j].end - 1}${l.keys[j].tween ? '~' : ''}`);
        }
        ls.push(`${l.name}[${ks.join(',')}]`);
      }
      this.layerLine = 'layers (top→bottom): ' + ls.join('  ');
      this.status = `anicraft_doc::evaluate -> DisplayList · anicraft_geom::Path::flatten (${r.doc})`;
      this.drawScene();
      this.drawCurve();
    } catch (e) {
      this.status = 'NAPI scene failed';
    }
  }

  rgba(hex: string, a: number): string {
    const r = parseInt(hex.substring(1, 3), 16);
    const g = parseInt(hex.substring(3, 5), 16);
    const b = parseInt(hex.substring(5, 7), 16);
    return `rgba(${r},${g},${b},${a.toFixed(3)})`;
  }

  tx(x: number, s: number, ox: number): number {
    return ox + x * s;
  }

  drawScene(): void {
    if (!this.canvasReady) {
      return;
    }
    try {
      const st = this.stage;
      this.ctx.fillStyle = st.background;
      this.ctx.fillRect(0, 0, this.cw, this.chh);
      const s = Math.min(this.cw / Math.max(1, st.w), this.chh / Math.max(1, st.h));
      const ox = (this.cw - st.w * s) * 0.5;
      const oy = (this.chh - st.h * s) * 0.5;
      for (let i = 0; i < this.items.length; i++) {
        const it = this.items[i];
        if (it.polys.length === 0) {
          continue;
        }
        this.ctx.beginPath();
        for (let p = 0; p < it.polys.length; p++) {
          const poly = it.polys[p];
          const pts = poly.pts;
          if (pts.length < 4) {
            continue;
          }
          this.ctx.moveTo(ox + pts[0] * s, oy + pts[1] * s);
          for (let k = 2; k + 1 < pts.length; k += 2) {
            this.ctx.lineTo(ox + pts[k] * s, oy + pts[k + 1] * s);
          }
          if (poly.closed) {
            this.ctx.closePath();
          }
        }
        const f = it.fill;
        if (f !== undefined) {
          if (f.kind === 'solid') {
            const col = f.color !== undefined ? f.color : '#888888';
            const al = f.alpha !== undefined ? f.alpha : 1;
            this.ctx.fillStyle = this.rgba(col, al);
            this.ctx.fill();
          } else if (f.kind === 'linear') {
            const x0 = f.x0 !== undefined ? f.x0 : 0;
            const y0 = f.y0 !== undefined ? f.y0 : 0;
            const x1 = f.x1 !== undefined ? f.x1 : 0;
            const y1 = f.y1 !== undefined ? f.y1 : 1;
            const lg = this.ctx.createLinearGradient(ox + x0 * s, oy + y0 * s, ox + x1 * s, oy + y1 * s);
            const stops = f.stops !== undefined ? f.stops : [];
            for (let k = 0; k < stops.length; k++) {
              lg.addColorStop(Math.max(0, Math.min(1, stops[k].o)), this.rgba(stops[k].c, stops[k].a));
            }
            this.ctx.fillStyle = lg;
            this.ctx.fill();
          } else if (f.kind === 'radial') {
            const cx = f.cx !== undefined ? f.cx : 0;
            const cy = f.cy !== undefined ? f.cy : 0;
            const rr = Math.max(1, (f.r !== undefined ? f.r : 1) * s);
            const rg = this.ctx.createRadialGradient(ox + cx * s, oy + cy * s, 0, ox + cx * s, oy + cy * s, rr);
            const stops = f.stops !== undefined ? f.stops : [];
            for (let k = 0; k < stops.length; k++) {
              rg.addColorStop(Math.max(0, Math.min(1, stops[k].o)), this.rgba(stops[k].c, stops[k].a));
            }
            this.ctx.fillStyle = rg;
            this.ctx.fill();
          } else {
            this.ctx.fillStyle = '#94a3b8';
            this.ctx.fill();
          }
        }
        const stk = it.stroke;
        if (stk !== undefined) {
          this.ctx.strokeStyle = this.rgba(stk.color, stk.alpha);
          this.ctx.lineWidth = Math.max(0.6, stk.width * s);
          this.ctx.stroke();
        }
      }
    } catch (e) {
      // canvas not ready
    }
  }

  drawCurve(): void {
    if (!this.curveReady) {
      return;
    }
    try {
      const w = this.ew;
      const h = this.eh;
      const pad = 14;
      this.cctx.fillStyle = '#0f172a';
      this.cctx.fillRect(0, 0, w, h);
      // grid
      this.cctx.strokeStyle = '#1e293b';
      this.cctx.lineWidth = 1;
      for (let i = 0; i <= 4; i++) {
        this.cctx.beginPath();
        this.cctx.moveTo(pad, pad + (h - pad * 2) * i / 4);
        this.cctx.lineTo(w - pad, pad + (h - pad * 2) * i / 4);
        this.cctx.stroke();
      }
      this.cctx.beginPath();
      this.cctx.moveTo(pad, pad);
      this.cctx.lineTo(pad, h - pad);
      this.cctx.lineTo(w - pad, h - pad);
      this.cctx.stroke();
      // linear reference
      this.cctx.strokeStyle = '#334155';
      this.cctx.beginPath();
      this.cctx.moveTo(pad, h - pad);
      this.cctx.lineTo(w - pad, pad);
      this.cctx.stroke();
      // easing curve
      if (this.easeSamples.length > 1) {
        this.cctx.strokeStyle = '#38bdf8';
        this.cctx.lineWidth = 2;
        this.cctx.beginPath();
        for (let i = 0; i < this.easeSamples.length; i++) {
          const t = this.easeSamples[i][0];
          const v = this.easeSamples[i][1];
          const px = pad + (w - pad * 2) * t;
          const py = h - pad - (h - pad * 2) * Math.max(-0.25, Math.min(1.25, v)) * 0.75;
          if (i === 0) {
            this.cctx.moveTo(px, py);
          } else {
            this.cctx.lineTo(px, py);
          }
        }
        this.cctx.stroke();
        // playhead dot
        const prog = this.frameCount > 1 ? this.frame / (this.frameCount - 1) : 0;
        let val = 0;
        for (let i = 1; i < this.easeSamples.length; i++) {
          if (this.easeSamples[i][0] >= prog) {
            const t0 = this.easeSamples[i - 1][0];
            const v0 = this.easeSamples[i - 1][1];
            const t1 = this.easeSamples[i][0];
            const v1 = this.easeSamples[i][1];
            val = v0 + (v1 - v0) * (t1 > t0 ? (prog - t0) / (t1 - t0) : 0);
            break;
          }
        }
        const dx = pad + (w - pad * 2) * prog;
        const dy = h - pad - (h - pad * 2) * Math.max(-0.25, Math.min(1.25, val)) * 0.75;
        this.cctx.fillStyle = '#f59e0b';
        this.cctx.beginPath();
        this.cctx.arc(dx, dy, 4, 0, Math.PI * 2);
        this.cctx.fill();
      }
    } catch (e) {
      // curve canvas not ready
    }
  }

  tick(): void {
    this.frame = this.frameCount > 0 ? (this.frame + 1) % this.frameCount : 0;
    this.render();
  }

  startPlay(): void {
    if (this.playing) {
      return;
    }
    this.playing = true;
    const delay = this.frameCount > 0 ? Math.max(16, Math.round(1000 / (48)) ) : 33;
    this.timerId = setInterval(() => {
      this.tick();
    }, delay);
  }

  stopPlay(): void {
    if (this.timerId >= 0) {
      clearInterval(this.timerId);
      this.timerId = -1;
    }
    this.playing = false;
  }

  currentDocId(): string {
    const sc = this.scenarios.length > 0 ? this.scenarios[this.docIdx % this.scenarios.length] : undefined;
    return sc !== undefined ? sc.id : 'demo';
  }

  updateKey(idx: number, patch: KeyPose): void {
    if (idx < 0 || idx >= this.keys.length) {
      return;
    }
    const nk: KeyPose[] = [];
    for (let i = 0; i < this.keys.length; i++) {
      nk.push(i === idx ? patch : this.keys[i]);
    }
    // sort by frame for the timeline builder, keep selection on the moved key
    nk.sort((a: KeyPose, b: KeyPose) => a.frame - b.frame);
    let sel = 0;
    for (let i = 0; i < nk.length; i++) {
      if (nk[i].frame === patch.frame) {
        sel = i;
      }
    }
    this.keys = nk;
    this.keyIdx = sel;
    this.render();
  }

  addKey(): void {
    const cur = this.keys.length > 0 ? this.keys[this.keyIdx % this.keys.length] : undefined;
    const fr = this.frame;
    for (let i = 0; i < this.keys.length; i++) {
      if (this.keys[i].frame === fr) {
        this.keyIdx = i;
        this.status = `keyframe at frame ${fr} already exists`;
        return;
      }
    }
    const pose: KeyPose = cur !== undefined
      ? { frame: fr, x: cur.x, y: cur.y, rot: cur.rot, sx: cur.sx, sy: cur.sy }
      : { frame: fr, x: 480, y: 300, rot: 0, sx: 1, sy: 1 };
    const nk: KeyPose[] = [];
    for (let i = 0; i < this.keys.length; i++) {
      nk.push(this.keys[i]);
    }
    nk.push(pose);
    nk.sort((a: KeyPose, b: KeyPose) => a.frame - b.frame);
    for (let i = 0; i < nk.length; i++) {
      if (nk[i].frame === fr) {
        this.keyIdx = i;
      }
    }
    this.keys = nk;
    this.render();
  }

  deleteKey(): void {
    if (this.keys.length <= 1) {
      this.status = 'at least one keyframe is needed';
      return;
    }
    const nk: KeyPose[] = [];
    for (let i = 0; i < this.keys.length; i++) {
      if (i !== this.keyIdx) {
        nk.push(this.keys[i]);
      }
    }
    this.keys = nk;
    this.keyIdx = Math.max(0, Math.min(this.keyIdx, nk.length - 1));
    this.render();
  }

  currentKey(): KeyPose {
    if (this.keys.length === 0) {
      return { frame: 0, x: 0, y: 0, rot: 0, sx: 1, sy: 1 };
    }
    return this.keys[this.keyIdx % this.keys.length];
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('AniCraft')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text('Timeline & easing workbench — upstream anicraft-doc / anicraft-geom')
          .fontSize(12)
          .fontColor('#475569')
          .width('100%')
        Text(this.versionLine)
          .fontSize(10)
          .fontColor('#555555')
          .width('100%')

        // ------- timeline preview (Rust evaluated display list) -------
        Canvas(this.ctx)
          .width(336)
          .height(189)
          .backgroundColor('#0b1220')
          .borderRadius(6)
          .onReady(() => {
            this.canvasReady = true;
            this.drawScene();
          })
        if (this.hasResult) {
          Column({ space: 3 }) {
            Text(this.infoLine).fontSize(11).fontColor('#0f172a').width('100%')
            Text(this.layerLine).fontSize(10).fontColor('#334155').width('100%')
          }.width('100%').padding(8).backgroundColor('#f1f5f9').borderRadius(8)
        }
        Text(this.status).fontSize(11).fontColor('#1d4ed8').width('100%')

        Row({ space: 8 }) {
          Button(this.playing ? 'Pause' : 'Play').fontSize(12).height(30)
            .backgroundColor(this.playing ? '#dc2626' : '#2563eb').fontColor('#ffffff')
            .onClick(() => {
              if (this.playing) {
                this.stopPlay();
              } else {
                this.startPlay();
              }
            })
          Button('Frame 0').fontSize(12).height(30).backgroundColor('#64748b').fontColor('#ffffff')
            .onClick(() => { this.stopPlay(); this.frame = 0; this.render(); })
          Button('Last').fontSize(12).height(30).backgroundColor('#64748b').fontColor('#ffffff')
            .onClick(() => { this.stopPlay(); this.frame = Math.max(0, this.frameCount - 1); this.render(); })
          Text(`${this.frame} / ${Math.max(0, this.frameCount - 1)}`).fontSize(12).fontColor('#0f172a')
        }.width('100%')

        Row({ space: 6 }) {
          Text('frame').fontSize(11).width(52)
          Slider({ value: this.frame, min: 0, max: Math.max(1, this.frameCount - 1), step: 1 }).layoutWeight(1)
            .onChange((v: number) => {
              this.stopPlay();
              this.frame = Math.round(v);
              this.render();
            })
          Text(this.frame.toFixed(0)).fontSize(11).width(36)
        }.width('100%')

        // ------- document / scenario chips -------
        Text('Document (upstream sample docs + editable keyframe lab)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.scenarios, (s: ScenarioMeta, i: number) => {
            Button(s.name).fontSize(11).height(28).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.docIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => {
                this.stopPlay();
                this.docIdx = i;
                this.frame = 0;
                this.render();
              })
          }, (s: ScenarioMeta) => s.id)
        }.width('100%')
        if (this.scenarios.length > 0) {
          Text(this.scenarios[this.docIdx % this.scenarios.length].desc).fontSize(10).fontColor('#64748b').width('100%')
        }

        // ------- easing curve editor -------
        Text('Easing curve (anicraft_doc::Easing::apply)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Canvas(this.cctx)
          .width(320)
          .height(120)
          .backgroundColor('#0f172a')
          .borderRadius(6)
          .onReady(() => {
            this.curveReady = true;
            this.drawCurve();
          })
        Text(this.curveLine).fontSize(11).fontColor('#4338ca').width('100%')
        Row({ space: 8 }) {
          Button('Presets').fontSize(11).height(26)
            .backgroundColor(!this.useBezier ? '#4338ca' : '#94a3b8').fontColor('#ffffff')
            .onClick(() => { this.useBezier = false; this.fetchEasing(); this.render(); })
          Button('Cubic-Bezier').fontSize(11).height(26)
            .backgroundColor(this.useBezier ? '#4338ca' : '#94a3b8').fontColor('#ffffff')
            .onClick(() => { this.useBezier = true; this.fetchEasing(); this.render(); })
        }.width('100%')
        if (!this.useBezier) {
          Flex({ wrap: FlexWrap.Wrap }) {
            ForEach(this.eases, (e: EaseMeta) => {
              Button(e.name).fontSize(10).height(24).margin({ right: 5, bottom: 4 })
                .backgroundColor(this.easingName === e.name && !this.useBezier ? '#0ea5e9' : '#cbd5e1')
                .fontColor(this.easingName === e.name && !this.useBezier ? '#ffffff' : '#0f172a')
                .onClick(() => {
                  this.easingName = e.name;
                  this.useBezier = false;
                  this.fetchEasing();
                  this.render();
                })
            }, (e: EaseMeta) => e.name)
          }.width('100%')
        } else {
          Row({ space: 6 }) {
            Text('x1').fontSize(11).width(36)
            Slider({ value: this.bzX1, min: 0, max: 1, step: 0.01 }).layoutWeight(1)
              .onChange((v: number) => { this.bzX1 = v; this.fetchEasing(); this.drawScene(); })
            Text(this.bzX1.toFixed(2)).fontSize(11).width(36)
          }.width('100%')
          Row({ space: 6 }) {
            Text('y1').fontSize(11).width(36)
            Slider({ value: this.bzY1, min: -1, max: 2, step: 0.01 }).layoutWeight(1)
              .onChange((v: number) => { this.bzY1 = v; this.fetchEasing(); })
            Text(this.bzY1.toFixed(2)).fontSize(11).width(36)
          }.width('100%')
          Row({ space: 6 }) {
            Text('x2').fontSize(11).width(36)
            Slider({ value: this.bzX2, min: 0, max: 1, step: 0.01 }).layoutWeight(1)
              .onChange((v: number) => { this.bzX2 = v; this.fetchEasing(); })
            Text(this.bzX2.toFixed(2)).fontSize(11).width(36)
          }.width('100%')
          Row({ space: 6 }) {
            Text('y2').fontSize(11).width(36)
            Slider({ value: this.bzY2, min: -1, max: 2, step: 0.01 }).layoutWeight(1)
              .onChange((v: number) => { this.bzY2 = v; this.fetchEasing(); })
            Text(this.bzY2.toFixed(2)).fontSize(11).width(36)
          }.width('100%')
        }

        // ------- editable keyframe lab -------
        if (this.currentDocId() === 'editable') {
          Text('Keyframe lab (upstream Document/Layer/Keyframe + tween evaluation)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
          Flex({ wrap: FlexWrap.Wrap }) {
            ForEach(this.keys, (k: KeyPose, i: number) => {
              Button(`K${i}@${k.frame}`).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
                .backgroundColor(this.keyIdx === i ? '#f59e0b' : '#cbd5e1')
                .fontColor(this.keyIdx === i ? '#ffffff' : '#0f172a')
                .onClick(() => { this.keyIdx = i; this.frame = k.frame; this.render(); })
            }, (k: KeyPose, i: number) => `${i}-${k.frame}`)
          }.width('100%')
          Row({ space: 8 }) {
            Button('Add key @ frame').fontSize(11).height(28).backgroundColor('#059669').fontColor('#ffffff')
              .onClick(() => { this.addKey(); })
            Button('Delete key').fontSize(11).height(28).backgroundColor('#dc2626').fontColor('#ffffff')
              .onClick(() => { this.deleteKey(); })
          }.width('100%')
          Row({ space: 6 }) {
            Text('key frame').fontSize(11).width(64)
            Slider({ value: this.currentKey().frame, min: 0, max: 47, step: 1 }).layoutWeight(1)
              .onChange((v: number) => {
                const c = this.currentKey();
                this.updateKey(this.keyIdx, { frame: Math.round(v), x: c.x, y: c.y, rot: c.rot, sx: c.sx, sy: c.sy });
              })
            Text(this.currentKey().frame.toFixed(0)).fontSize(11).width(36)
          }.width('100%')
          Row({ space: 6 }) {
            Text('x').fontSize(11).width(64)
            Slider({ value: this.currentKey().x, min: 0, max: 960, step: 2 }).layoutWeight(1)
              .onChange((v: number) => {
                const c = this.currentKey();
                this.updateKey(this.keyIdx, { frame: c.frame, x: v, y: c.y, rot: c.rot, sx: c.sx, sy: c.sy });
              })
            Text(this.currentKey().x.toFixed(0)).fontSize(11).width(36)
          }.width('100%')
          Row({ space: 6 }) {
            Text('y').fontSize(11).width(64)
            Slider({ value: this.currentKey().y, min: 0, max: 540, step: 2 }).layoutWeight(1)
              .onChange((v: number) => {
                const c = this.currentKey();
                this.updateKey(this.keyIdx, { frame: c.frame, x: c.x, y: v, rot: c.rot, sx: c.sx, sy: c.sy });
              })
            Text(this.currentKey().y.toFixed(0)).fontSize(11).width(36)
          }.width('100%')
          Row({ space: 6 }) {
            Text('rotation').fontSize(11).width(64)
            Slider({ value: this.currentKey().rot, min: -180, max: 180, step: 1 }).layoutWeight(1)
              .onChange((v: number) => {
                const c = this.currentKey();
                this.updateKey(this.keyIdx, { frame: c.frame, x: c.x, y: c.y, rot: v, sx: c.sx, sy: c.sy });
              })
            Text(this.currentKey().rot.toFixed(0)).fontSize(11).width(36)
          }.width('100%')
          Row({ space: 6 }) {
            Text('scale x').fontSize(11).width(64)
            Slider({ value: this.currentKey().sx, min: 0.4, max: 1.8, step: 0.02 }).layoutWeight(1)
              .onChange((v: number) => {
                const c = this.currentKey();
                this.updateKey(this.keyIdx, { frame: c.frame, x: c.x, y: c.y, rot: c.rot, sx: v, sy: c.sy });
              })
            Text(this.currentKey().sx.toFixed(2)).fontSize(11).width(36)
          }.width('100%')
          Row({ space: 6 }) {
            Text('scale y').fontSize(11).width(64)
            Slider({ value: this.currentKey().sy, min: 0.4, max: 1.8, step: 0.02 }).layoutWeight(1)
              .onChange((v: number) => {
                const c = this.currentKey();
                this.updateKey(this.keyIdx, { frame: c.frame, x: c.x, y: c.y, rot: c.rot, sx: c.sx, sy: v });
              })
            Text(this.currentKey().sy.toFixed(2)).fontSize(11).width(36)
          }.width('100%')
          Row({ space: 6 }) {
            Text('radius').fontSize(11).width(64)
            Slider({ value: this.radius, min: 16, max: 80, step: 1 }).layoutWeight(1)
              .onChange((v: number) => { this.radius = v; this.render(); })
            Text(this.radius.toFixed(0)).fontSize(11).width(36)
          }.width('100%')
        }

        Text('Limit: the ArkUI page drives upstream anicraft-doc (sample docs, keyframe/tween evaluation, easing apply) and anicraft-geom; the egui desktop UI, importers and exporter are not part of this port. Not yet run on a physical HarmonyOS device.')
          .fontSize(10).fontColor('#6b7280').width('100%')
      }
      .padding(16)
      .width('100%')
    }
    .width('100%')
    .height('100%')
    .backgroundColor('#ffffff')
  }
}
