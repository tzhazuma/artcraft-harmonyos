import pc from 'libphotocraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
  crates: string[];
  adjusted_via: string[];
}

interface ParamMeta {
  name: string;
  min: number;
  max: number;
  step: number;
  def: number;
}

interface OpMeta {
  op: string;
  label: string;
  params: ParamMeta[];
  presets: string[];
  flagLabel: string;
}

interface StackEntry {
  id: number;
  op: string;
  label: string;
  p: number[];
  flag: boolean;
  preset: string;
  presetIdx: number;
}

interface OpOut {
  index: number;
  label: string;
}

interface Stats {
  mean: number[];
  luma_mean: number;
  luma_std: number;
  clip_black: number;
  clip_white: number;
  saturation: number;
  hist: number[];
}

interface StatsPair {
  before: Stats;
  after: Stats;
}

interface Probe {
  name: string;
  before: string;
  after: string;
  after_rgb: number[];
}

interface RenderResult {
  ok: boolean;
  error?: string;
  tag: string;
  width: number;
  height: number;
  preview_w: number;
  preview_h: number;
  ops: OpOut[];
  before: string[];
  after: string[];
  stats: StatsPair;
  probes: Probe[];
}

function P(name: string, min: number, max: number, step: number, def: number): ParamMeta {
  const m: ParamMeta = { name: name, min: min, max: max, step: step, def: def };
  return m;
}

const OP_DEFS: OpMeta[] = [
  {
    op: 'brightness_contrast', label: 'Brightness/Contrast',
    params: [P('brightness', -150, 150, 1, 20), P('contrast', -100, 100, 1, 10)],
    presets: [], flagLabel: 'legacy (CS2 maths)'
  },
  {
    op: 'exposure', label: 'Exposure',
    params: [P('exposure', -3, 3, 0.05, 0.3), P('offset', -0.5, 0.5, 0.01, 0), P('gamma', 0.2, 3, 0.02, 1)],
    presets: [], flagLabel: ''
  },
  {
    op: 'levels', label: 'Levels',
    params: [
      P('in_black', 0, 0.5, 0.01, 0), P('in_white', 0.5, 1, 0.01, 1), P('gamma', 0.2, 3, 0.02, 1),
      P('out_black', 0, 0.3, 0.01, 0), P('out_white', 0.7, 1, 0.01, 1)
    ],
    presets: [], flagLabel: ''
  },
  {
    op: 'curves', label: 'Curves (3 points)',
    params: [P('black out', 0, 0.3, 0.01, 0), P('mid out', 0.2, 0.8, 0.01, 0.55), P('white out', 0.7, 1, 0.01, 1)],
    presets: [], flagLabel: 'pencil mode'
  },
  {
    op: 'vibrance', label: 'Vibrance',
    params: [
      P('vibrance', -100, 100, 1, 30), P('saturation', -100, 100, 1, 0),
      P('temperature', -100, 100, 1, 0), P('tint', -100, 100, 1, 0)
    ],
    presets: [], flagLabel: 'use legacy'
  },
  {
    op: 'hue_saturation', label: 'Hue/Saturation',
    params: [P('hue', -180, 180, 1, 0), P('saturation', -100, 100, 1, 20), P('lightness', -100, 100, 1, 0)],
    presets: [], flagLabel: 'colorize'
  },
  {
    op: 'photo_filter', label: 'Photo Filter',
    params: [P('density', 0, 100, 1, 25)],
    presets: ['warming85', 'warming81', 'cooling82', 'cooling80', 'sepia'],
    flagLabel: 'preserve luminosity'
  },
  {
    op: 'black_white', label: 'Black & White',
    params: [],
    presets: ['default', 'red', 'yellow', 'green', 'blue', 'magenta', 'infrared'],
    flagLabel: 'tint sepia'
  },
  {
    op: 'gradient_map', label: 'Gradient Map',
    params: [],
    presets: ['bw', 'sepia', 'sunset', 'cyanotype'],
    flagLabel: 'reverse'
  },
  {
    op: 'posterize', label: 'Posterize',
    params: [P('levels', 2, 16, 1, 6)],
    presets: [], flagLabel: ''
  },
  {
    op: 'threshold', label: 'Threshold',
    params: [P('level', 0, 1, 0.01, 0.5)],
    presets: [], flagLabel: ''
  },
  {
    op: 'invert', label: 'Invert',
    params: [], presets: [], flagLabel: ''
  }
];

function metaOf(op: string): OpMeta {
  for (let i = 0; i < OP_DEFS.length; i++) {
    if (OP_DEFS[i].op === op) {
      return OP_DEFS[i];
    }
  }
  return OP_DEFS[0];
}

function numStr(v: number): string {
  return v.toFixed(4);
}

function opToJson(e: StackEntry): string {
  const v = e.p;
  if (e.op === 'brightness_contrast') {
    return `{"op":"brightness_contrast","brightness":${numStr(v[0])},"contrast":${numStr(v[1])},"legacy":${e.flag}}`;
  }
  if (e.op === 'exposure') {
    return `{"op":"exposure","exposure":${numStr(v[0])},"offset":${numStr(v[1])},"gamma":${numStr(v[2])}}`;
  }
  if (e.op === 'levels') {
    return `{"op":"levels","in_black":${numStr(v[0])},"in_white":${numStr(v[1])},"gamma":${numStr(v[2])},"out_black":${numStr(v[3])},"out_white":${numStr(v[4])}}`;
  }
  if (e.op === 'curves') {
    return `{"op":"curves","points":[[0,${numStr(v[0])}],[0.5,${numStr(v[1])}],[1,${numStr(v[2])}]],"pencil":${e.flag}}`;
  }
  if (e.op === 'vibrance') {
    return `{"op":"vibrance","vibrance":${numStr(v[0])},"saturation":${numStr(v[1])},"temperature":${numStr(v[2])},"tint":${numStr(v[3])},"use_legacy":${e.flag}}`;
  }
  if (e.op === 'hue_saturation') {
    return `{"op":"hue_saturation","hue":${numStr(v[0])},"saturation":${numStr(v[1])},"lightness":${numStr(v[2])},"colorize":${e.flag}}`;
  }
  if (e.op === 'photo_filter') {
    return `{"op":"photo_filter","preset":"${e.preset}","density":${numStr(v[0])},"preserve_luminosity":${e.flag}}`;
  }
  if (e.op === 'black_white') {
    if (e.flag) {
      return `{"op":"black_white","preset":"${e.preset}","tint":[0.85,0.74,0.6]}`;
    }
    return `{"op":"black_white","preset":"${e.preset}"}`;
  }
  if (e.op === 'gradient_map') {
    return `{"op":"gradient_map","preset":"${e.preset}","reverse":${e.flag}}`;
  }
  if (e.op === 'posterize') {
    return `{"op":"posterize","levels":${Math.round(v[0])}}`;
  }
  if (e.op === 'threshold') {
    return `{"op":"threshold","level":${numStr(v[0])}}`;
  }
  return '{"op":"invert"}';
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State stack: StackEntry[] = [];
  @State status: string = '';
  @State showAfter: boolean = true;
  @State before: string[] = [];
  @State after: string[] = [];
  @State statsBefore: Stats | undefined = undefined;
  @State statsAfter: Stats | undefined = undefined;
  @State probes: Probe[] = [];
  @State opLabels: string[] = [];
  @State conn: string = '(Rust engine)';
  @State hasResult: boolean = false;

  private nextId: number = 1;
  private pw: number = 32;
  private ph: number = 20;
  private canvasReady: boolean = false;
  private histReady: boolean = false;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);
  private histSettings: RenderingContextSettings = new RenderingContextSettings(true);
  private histCtx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.histSettings);

  aboutToAppear(): void {
    try {
      const v = JSON.parse(pc.version()) as VersionInfo;
      this.versionLine = `${v.bridge} ${v.version} · upstream ${v.upstream_tag} · ${v.crates.slice(0, 4).join(', ')}...`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    this.addInitialOps();
    this.render();
  }

  addInitialOps(): void {
    this.addOp('exposure');
    this.addOp('brightness_contrast');
    this.addOp('vibrance');
    this.addOp('photo_filter');
  }

  makeEntry(op: string): StackEntry {
    const meta = metaOf(op);
    const p: number[] = [];
    for (let i = 0; i < meta.params.length; i++) {
      p.push(meta.params[i].def);
    }
    let flag = false;
    if (op === 'vibrance') {
      flag = true; // use legacy matches the measured table default of the batch-1 reference
    }
    if (op === 'photo_filter') {
      flag = true;
    }
    if (op === 'brightness_contrast') {
      flag = false;
    }
    let preset = '';
    if (meta.presets.length > 0) {
      preset = meta.presets[0];
    }
    const e: StackEntry = {
      id: this.nextId,
      op: op,
      label: meta.label,
      p: p,
      flag: flag,
      preset: preset,
      presetIdx: 0
    };
    this.nextId = this.nextId + 1;
    return e;
  }

  addOp(op: string): void {
    if (this.stack.length >= 12) {
      this.status = 'stack limit is 12 ops';
      return;
    }
    this.stack = this.stack.concat([this.makeEntry(op)]);
    this.status = `added ${metaOf(op).label}`;
    this.render();
  }

  removeOp(id: number): void {
    const next: StackEntry[] = [];
    for (let i = 0; i < this.stack.length; i++) {
      if (this.stack[i].id !== id) {
        next.push(this.stack[i]);
      }
    }
    this.stack = next;
    this.render();
  }

  clearStack(): void {
    this.stack = [];
    this.render();
  }

  entryIndex(id: number): number {
    for (let i = 0; i < this.stack.length; i++) {
      if (this.stack[i].id === id) {
        return i;
      }
    }
    return -1;
  }

  updateParam(id: number, j: number, value: number): void {
    const i = this.entryIndex(id);
    if (i < 0) {
      return;
    }
    const e = this.stack[i];
    e.p[j] = value;
    this.stack = this.stack.slice();
    this.render();
  }

  toggleFlag(id: number): void {
    const i = this.entryIndex(id);
    if (i < 0) {
      return;
    }
    const e = this.stack[i];
    e.flag = !e.flag;
    this.stack = this.stack.slice();
    this.render();
  }

  cyclePreset(id: number): void {
    const i = this.entryIndex(id);
    if (i < 0) {
      return;
    }
    const e = this.stack[i];
    const meta = metaOf(e.op);
    if (meta.presets.length === 0) {
      return;
    }
    e.presetIdx = (e.presetIdx + 1) % meta.presets.length;
    e.preset = meta.presets[e.presetIdx];
    this.stack = this.stack.slice();
    this.render();
  }

  stackJson(): string {
    const parts: string[] = [];
    for (let i = 0; i < this.stack.length; i++) {
      parts.push(opToJson(this.stack[i]));
    }
    return '{"ops":[' + parts.join(',') + ']}';
  }

  render(): void {
    try {
      const r = JSON.parse(pc.render(this.stackJson())) as RenderResult;
      if (!r.ok) {
        this.status = 'error: ' + (r.error !== undefined ? r.error : '?');
        return;
      }
      this.before = r.before;
      this.after = r.after;
      this.pw = r.preview_w;
      this.ph = r.preview_h;
      this.statsBefore = r.stats.before;
      this.statsAfter = r.stats.after;
      this.probes = r.probes;
      const labels: string[] = [];
      for (let i = 0; i < r.ops.length; i++) {
        labels.push(r.ops[i].label);
      }
      this.opLabels = labels;
      this.hasResult = true;
      this.status = `${r.ops.length} adjustment(s) applied by photocraft_compose::adjust::apply_in on ${r.width}×${r.height} sRGB`;
      this.drawPreview();
      this.drawHist();
    } catch (e) {
      this.status = 'NAPI render failed';
    }
  }

  drawPreview(): void {
    if (!this.canvasReady) {
      return;
    }
    const cells = this.showAfter ? this.after : this.before;
    const cw = 10;
    const chh = 10;
    try {
      this.ctx.fillStyle = '#000000';
      this.ctx.fillRect(0, 0, this.ctx.width, this.ctx.height);
      for (let y = 0; y < this.ph; y++) {
        for (let x = 0; x < this.pw; x++) {
          const idx = y * this.pw + x;
          if (idx < cells.length) {
            this.ctx.fillStyle = cells[idx];
            this.ctx.fillRect(x * cw, y * chh, cw, chh);
          }
        }
      }
    } catch (e) {
      // canvas not ready
    }
  }

  drawHist(): void {
    if (!this.histReady) {
      return;
    }
    const st = this.statsAfter;
    if (st === undefined) {
      return;
    }
    try {
      const w = 320;
      const h = 60;
      this.histCtx.fillStyle = '#f8fafc';
      this.histCtx.fillRect(0, 0, w, h);
      let maxV = 1;
      for (let i = 0; i < st.hist.length; i++) {
        if (st.hist[i] > maxV) {
          maxV = st.hist[i];
        }
      }
      const bw = w / st.hist.length;
      for (let i = 0; i < st.hist.length; i++) {
        const bh = Math.round((st.hist[i] / maxV) * (h - 4));
        this.histCtx.fillStyle = '#2563eb';
        this.histCtx.fillRect(i * bw + 1, h - bh, bw - 2, bh);
      }
    } catch (e) {
      // canvas not ready
    }
  }

  statLine(s: Stats | undefined): string {
    if (s === undefined) {
      return '';
    }
    const r = (v: number): string => (v * 255).toFixed(1);
    return `mean rgb(${r(s.mean[0])}, ${r(s.mean[1])}, ${r(s.mean[2])})  luma ${s.luma_mean.toFixed(3)} ± ${s.luma_std.toFixed(3)}  ` +
      `clip ${(s.clip_black * 100).toFixed(1)}% / ${(s.clip_white * 100).toFixed(1)}%  sat ${s.saturation.toFixed(3)}`;
  }

  presetLabel(e: StackEntry): string {
    const meta = metaOf(e.op);
    if (meta.presets.length === 0) {
      return '';
    }
    return `preset: ${e.preset}`;
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('PhotoCraft Core')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text(this.versionLine)
          .fontSize(11)
          .fontColor('#555555')
          .width('100%')

        // ---------- live preview (Canvas drawn from Rust pixel output) ----------
        Row({ space: 8 }) {
          Canvas(this.ctx)
            .width(320)
            .height(200)
            .backgroundColor('#000000')
            .borderRadius(4)
            .onReady(() => {
              this.canvasReady = true;
              this.drawPreview();
            })
        }.width('100%')

        Row({ space: 8 }) {
          Button('Before (scan)').fontSize(12).height(28)
            .backgroundColor(this.showAfter ? '#9ca3af' : '#2563eb')
            .onClick(() => { this.showAfter = false; this.drawPreview(); })
          Button('After (engine)').fontSize(12).height(28)
            .backgroundColor(this.showAfter ? '#2563eb' : '#9ca3af')
            .onClick(() => { this.showAfter = true; this.drawPreview(); })
          Text('luma histogram (after)').fontSize(11).fontColor('#6b7280')
        }.width('100%')
        Canvas(this.histCtx)
          .width(320)
          .height(60)
          .backgroundColor('#f8fafc')
          .borderRadius(4)
          .onReady(() => {
            this.histReady = true;
            this.drawHist();
          })

        Text('Procedural test photo: sky gradient + sun, skin/colour patches, grey ramp (64×40, sRGB). The engine has no image I/O here; every render rebuilds the buffer and applies the stack sequentially through Rust.')
          .fontSize(11).fontColor('#6b7280').width('100%')

        // ---------- statistics ----------
        if (this.hasResult) {
          Column({ space: 2 }) {
            Text(`BEFORE  ${this.statLine(this.statsBefore)}`).fontSize(11).fontColor('#475569').width('100%')
            Text(`AFTER   ${this.statLine(this.statsAfter)}`).fontSize(11).fontColor('#0f172a').width('100%')
            Text(`pipeline: ${this.opLabels.length > 0 ? this.opLabels.join(' → ') : '(identity)'}`)
              .fontSize(11).fontColor('#7c3aed').width('100%')
          }.width('100%').padding(8).backgroundColor('#f1f5f9').borderRadius(8)
        }
        Text(this.status).fontSize(12).fontColor('#1d4ed8').width('100%')

        // ---------- colour probes (adjust_color per pixel through the same stack) ----------
        if (this.probes.length > 0) {
          Text('Colour probes (photocraft_compose::adjust::adjust_color through the whole stack)')
            .fontSize(12).fontColor('#374151').width('100%')
          Flex({ wrap: FlexWrap.Wrap }) {
            ForEach(this.probes, (p: Probe) => {
              Row({ space: 4 }) {
                Text(p.name).fontSize(11).fontColor('#334155')
                Text('      ').fontSize(11).backgroundColor(p.before).border({ width: 1, color: '#cbd5e1' })
                Text('→').fontSize(11).fontColor('#64748b')
                Text('      ').fontSize(11).backgroundColor(p.after).border({ width: 1, color: '#cbd5e1' })
                Text(p.after).fontSize(10).fontColor('#64748b')
              }.margin({ right: 10, bottom: 4 })
            }, (p: Probe) => `${p.name}-${p.after}`)
          }.width('100%')
        }

        // ---------- add-op chips ----------
        Text('Add adjustment (photocraft_doc::adjust::Adjustment)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(OP_DEFS, (m: OpMeta) => {
            Button('+ ' + m.label).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor('#0f766e')
              .onClick(() => { this.addOp(m.op); })
          }, (m: OpMeta) => m.op)
          Button('Clear stack').fontSize(11).height(26).margin({ right: 6, bottom: 4 })
            .backgroundColor('#dc2626')
            .onClick(() => { this.clearStack(); })
        }.width('100%')

        // ---------- editable stack ----------
        if (this.stack.length === 0) {
          Text('Stack is empty — the identity render equals the source buffer.').fontSize(12).fontColor('#6b7280').width('100%')
        }
        ForEach(this.stack, (e: StackEntry, order: number) => {
          Column({ space: 4 }) {
            Row({ space: 8 }) {
              Text(`${order + 1}. ${e.label}`).fontSize(14).fontWeight(FontWeight.Medium).fontColor('#0f172a')
              Blank()
              Button('Remove').fontSize(11).height(24).backgroundColor('#dc2626')
                .onClick(() => { this.removeOp(e.id); })
            }.width('100%')

            if (metaOf(e.op).presets.length > 0) {
              Button(this.presetLabel(e)).fontSize(11).height(26).backgroundColor('#7c3aed')
                .onClick(() => { this.cyclePreset(e.id); })
            }
            if (metaOf(e.op).flagLabel.length > 0) {
              Button(`${metaOf(e.op).flagLabel}: ${e.flag ? 'ON' : 'OFF'}`)
                .fontSize(11).height(26)
                .backgroundColor(e.flag ? '#2563eb' : '#9ca3af')
                .onClick(() => { this.toggleFlag(e.id); })
            }
            ForEach(metaOf(e.op).params, (pm: ParamMeta, j: number) => {
              Row({ space: 6 }) {
                Text(pm.name).fontSize(11).fontColor('#334155').width(86)
                Slider({ value: e.p[j], min: pm.min, max: pm.max, step: pm.step, style: SliderStyle.OutSet })
                  .layoutWeight(1)
                  .onChange((v: number) => { this.updateParam(e.id, j, v); })
                Text(e.p[j].toFixed(2)).fontSize(11).fontColor('#0f172a').width(46)
              }.width('100%')
            }, (pm: ParamMeta, j: number) => `${e.id}-${pm.name}`)
          }
          .width('100%')
          .padding(8)
          .backgroundColor('#ffffff')
          .borderRadius(8)
          .border({ width: 1, color: '#e2e8f0' })
          .margin({ bottom: 6 })
        }, (e: StackEntry, order: number) => `${e.id}-${order}`)

        Text('Limitation: this ArkUI page drives the real upstream CPU adjustment engine on a generated test photograph; the egui layer, PSD/RAW I/O and GPU paths are not included in this port. Not yet run on a physical HarmonyOS device.')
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
