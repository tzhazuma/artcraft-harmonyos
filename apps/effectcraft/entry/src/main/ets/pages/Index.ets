import ec from 'libeffectcraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
  crates: string[];
  core: string;
}

interface ModeInfo {
  id: string;
  name: string;
  hdr: boolean;
}

interface Catalog {
  modes: ModeInfo[];
  grades: string[];
  presets: PresetInfo[];
}

interface LayerSpec {
  color: string;
  x: number;
  y: number;
  w: number;
  h: number;
  rot: number;
  feather: number;
  opacity: number;
  mode: string;
  round: boolean;
}

interface PresetInfo {
  name: string;
  bg: string;
  layers: LayerSpec[];
}

interface RenderStats {
  mean: number[];
  luma: number;
  layer_hits: number;
  layers: number;
}

interface RenderResult {
  ok: boolean;
  error?: string;
  tag: string;
  width: number;
  height: number;
  cells: string[];
  stats: RenderStats;
  bg: string;
  grade: string;
}

interface AdjustResult {
  ok: boolean;
  input: string;
  normalised: string;
  candidate: string;
  hsl: number[];
  hsv: number[];
  luminance: number;
  alpha: number;
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State status: string = '';
  @State modeNames: string[] = [];
  @State grades: string[] = [];
  @State presetNames: string[] = [];
  @State presetJson: string = '[]';
  @State gradeIdx: number = 0;
  @State amount: number = 1;
  @State noise: number = 0;
  @State layerCount: number = 2;

  @State l1ColorIdx: number = 0;
  @State l1X: number = 0.38;
  @State l1Y: number = 0.45;
  @State l1Size: number = 0.5;
  @State l1Rot: number = 0;
  @State l1Feather: number = 0.25;
  @State l1Opacity: number = 1;
  @State l1ModeIdx: number = 1;
  @State l2ColorIdx: number = 1;
  @State l2X: number = 0.62;
  @State l2Y: number = 0.55;
  @State l2Size: number = 0.45;
  @State l2Rot: number = 20;
  @State l2Feather: number = 0.2;
  @State l2Opacity: number = 0.9;
  @State l2ModeIdx: number = 1;
  @State l3ColorIdx: number = 2;
  @State l3X: number = 0.5;
  @State l3Y: number = 0.5;
  @State l3Size: number = 0.3;
  @State l3Rot: number = -10;
  @State l3Feather: number = 0;
  @State l3Opacity: number = 0.8;
  @State l3ModeIdx: number = 0;

  @State statLine: string = '';
  @State adjustLine: string = '';
  @State bgHex: string = '#0b1020';

  private colors: string[] = ['#ff2d95', '#27e0ff', '#facc15', '#22c55e', '#f97316', '#a855f7', '#ffffff'];
  private cells: string[] = [];
  private pw: number = 36;
  private ph: number = 24;
  private canvasReady: boolean = false;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);

  aboutToAppear(): void {
    try {
      const v = JSON.parse(ec.version()) as VersionInfo;
      this.versionLine = `${v.bridge} ${v.version} · upstream ${v.upstream_tag} · ${v.crates.join(', ')}`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    try {
      const c = JSON.parse(ec.catalog()) as Catalog;
      const mn: string[] = [];
      for (let i = 0; i < c.modes.length; i++) {
        mn.push(c.modes[i].name);
      }
      this.modeNames = mn;
      this.grades = c.grades;
      const pn: string[] = [];
      for (let i = 0; i < c.presets.length; i++) {
        pn.push(c.presets[i].name);
      }
      this.presetNames = pn;
      this.presetJson = JSON.stringify(c.presets);
    } catch (e) {
      this.status = 'catalog query failed';
    }
    this.renderAll();
  }

  num(v: number): string {
    return v.toFixed(3);
  }

  modeName(idx: number): string {
    if (this.modeNames.length === 0) {
      return 'Normal';
    }
    return this.modeNames[idx % this.modeNames.length];
  }

  layerJson(i: number, colorIdx: number, x: number, y: number, size: number, rot: number, feather: number, opacity: number, modeIdx: number): string {
    return `{"color":"${this.colors[colorIdx % this.colors.length]}","x":${this.num(x)},"y":${this.num(y)},"w":${this.num(size)},"h":${this.num(size)},` +
      `"rot":${this.num(rot)},"feather":${this.num(feather)},"opacity":${this.num(opacity)},"mode":"${this.modeName(modeIdx)}","round":true}`;
  }

  renderAll(): void {
    this.renderScene();
    this.adjust();
  }

  renderScene(): void {
    try {
      const layers: string[] = [
        this.layerJson(0, this.l1ColorIdx, this.l1X, this.l1Y, this.l1Size, this.l1Rot, this.l1Feather, this.l1Opacity, this.l1ModeIdx)
      ];
      if (this.layerCount > 1) {
        layers.push(this.layerJson(1, this.l2ColorIdx, this.l2X, this.l2Y, this.l2Size, this.l2Rot, this.l2Feather, this.l2Opacity, this.l2ModeIdx));
      }
      if (this.layerCount > 2) {
        layers.push(this.layerJson(2, this.l3ColorIdx, this.l3X, this.l3Y, this.l3Size, this.l3Rot, this.l3Feather, this.l3Opacity, this.l3ModeIdx));
      }
      const grade = this.grades.length > 0 ? this.grades[this.gradeIdx % this.grades.length] : 'normal';
      const args = `{"bg":"${this.bgHex}","noise":${this.num(this.noise)},"grade":"${grade}","amount":${this.num(this.amount)},"layers":[${layers.join(',')}]}`;
      const r = JSON.parse(ec.render(args)) as RenderResult;
      if (!r.ok) {
        this.status = 'render error: ' + (r.error !== undefined ? r.error : '?');
        return;
      }
      this.cells = r.cells;
      this.pw = r.width;
      this.ph = r.height;
      this.statLine = `mean rgb(${r.stats.mean[0]}, ${r.stats.mean[1]}, ${r.stats.mean[2]}) · luma ${r.stats.luma} · ` +
        `${r.stats.layers} layers · ${r.stats.layer_hits} pixel hits · bg ${r.bg} · grade ${r.grade}`;
      this.status = `effectcraft_color::blend::blend_pixel x ${r.stats.layer_hits} on ${r.width}×${r.height} grid (${r.tag})`;
      this.drawScene();
    } catch (e) {
      this.status = 'NAPI render failed';
    }
  }

  adjust(): void {
    try {
      const r = JSON.parse(ec.adjust(`{"color":"${this.bgHex}"}`)) as AdjustResult;
      if (r.ok) {
        this.adjustLine = `Rgba::from_hex(${r.input}) → ${r.normalised} · hsl(${r.hsl.join(', ')}) · hsv(${r.hsv.join(', ')}) · ` +
          `luminance ${r.luminance} · alpha ${r.alpha} · complement ${r.candidate}`;
      }
    } catch (e) {
      this.adjustLine = 'adjust failed';
    }
  }

  drawScene(): void {
    if (!this.canvasReady) {
      return;
    }
    try {
      const cell = 8;
      this.ctx.fillStyle = '#000000';
      this.ctx.fillRect(0, 0, this.pw * cell, this.ph * cell);
      for (let y = 0; y < this.ph; y++) {
        for (let x = 0; x < this.pw; x++) {
          const idx = y * this.pw + x;
          if (idx < this.cells.length) {
            this.ctx.fillStyle = this.cells[idx];
            this.ctx.fillRect(x * cell, y * cell, cell, cell);
          }
        }
      }
    } catch (e) {
      // canvas not ready
    }
  }

  applyPreset(i: number): void {
    try {
      const presets = JSON.parse(this.presetJson) as PresetInfo[];
      if (i < 0 || i >= presets.length) {
        return;
      }
      const p = presets[i];
      this.bgHex = p.bg;
      this.layerCount = p.layers.length;
      if (p.layers.length > 0) {
        const a = p.layers[0];
        this.l1ColorIdx = this.colorIndex(a.color);
        this.l1X = a.x;
        this.l1Y = a.y;
        this.l1Size = a.w;
        this.l1Rot = a.rot;
        this.l1Feather = a.feather;
        this.l1Opacity = a.opacity;
        this.l1ModeIdx = this.modeIndex(a.mode);
      }
      if (p.layers.length > 1) {
        const b = p.layers[1];
        this.l2ColorIdx = this.colorIndex(b.color);
        this.l2X = b.x;
        this.l2Y = b.y;
        this.l2Size = b.w;
        this.l2Rot = b.rot;
        this.l2Feather = b.feather;
        this.l2Opacity = b.opacity;
        this.l2ModeIdx = this.modeIndex(b.mode);
      }
      this.renderAll();
    } catch (e) {
      this.status = 'preset apply failed';
    }
  }

  colorIndex(hex: string): number {
    for (let i = 0; i < this.colors.length; i++) {
      if (this.colors[i].toLowerCase() === hex.toLowerCase()) {
        return i;
      }
    }
    return 0;
  }

  modeIndex(name: string): number {
    for (let i = 0; i < this.modeNames.length; i++) {
      if (this.modeNames[i].toLowerCase() === name.toLowerCase()) {
        return i;
      }
    }
    return 0;
  }

  cycleMode(current: number): number {
    if (this.modeNames.length === 0) {
      return 0;
    }
    return (current + 1) % this.modeNames.length;
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('EffectCraft Core')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text(this.versionLine)
          .fontSize(11)
          .fontColor('#555555')
          .width('100%')

        Canvas(this.ctx)
          .width(288)
          .height(192)
          .backgroundColor('#000000')
          .borderRadius(4)
          .onReady(() => {
            this.canvasReady = true;
            this.drawScene();
          })
        Text(this.statLine).fontSize(11).fontColor('#0f172a').width('100%')
        Text(this.adjustLine).fontSize(10).fontColor('#334155').width('100%')
        Text(this.status).fontSize(11).fontColor('#1d4ed8').width('100%')

        Text('Presets').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.presetNames, (name: string, i: number) => {
            Button(name).fontSize(11).height(26).margin({ right: 6, bottom: 4 }).backgroundColor('#0f766e')
              .onClick(() => { this.applyPreset(i); })
          }, (name: string) => name)
        }.width('100%')

        Text('Global grade (effectcraft_color::{rgb_to_hsl, hsl_to_rgb, rgb_to_hsv, hsv_to_rgb})').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.grades, (g: string, i: number) => {
            Button(g).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.gradeIdx === i ? '#7c3aed' : '#94a3b8')
              .onClick(() => { this.gradeIdx = i; this.renderScene(); })
          }, (g: string) => g)
        }.width('100%')
        Row({ space: 6 }) {
          Text('amount').fontSize(11).width(78)
          Slider({ value: this.amount, min: 0, max: 2, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.amount = v; this.renderScene(); })
          Text(this.amount.toFixed(2)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('noise').fontSize(11).width(78)
          Slider({ value: this.noise, min: 0, max: 1, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.noise = v; this.renderScene(); })
          Text(this.noise.toFixed(2)).fontSize(11).width(44)
        }.width('100%')

        Text('Background').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.colors, (c: string, i: number) => {
            Button(c).fontSize(10).height(24).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.colorIndex(this.bgHex) === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.bgHex = c; this.renderAll(); })
          }, (c: string) => c)
        }.width('100%')

        Text(`Layers (${this.layerCount}) — blend mode + shape controls`).fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          Button('1 layer').fontSize(11).height(26).margin({ right: 6, bottom: 4 }).backgroundColor(this.layerCount === 1 ? '#0f766e' : '#94a3b8')
            .onClick(() => { this.layerCount = 1; this.renderScene(); })
          Button('2 layers').fontSize(11).height(26).margin({ right: 6, bottom: 4 }).backgroundColor(this.layerCount === 2 ? '#0f766e' : '#94a3b8')
            .onClick(() => { this.layerCount = 2; this.renderScene(); })
          Button('3 layers').fontSize(11).height(26).margin({ right: 6, bottom: 4 }).backgroundColor(this.layerCount === 3 ? '#0f766e' : '#94a3b8')
            .onClick(() => { this.layerCount = 3; this.renderScene(); })
        }.width('100%')

        Row({ space: 6 }) {
          Button(`L1 ${this.modeName(this.l1ModeIdx)}`).fontSize(10).height(24).backgroundColor('#7c3aed')
            .onClick(() => { this.l1ModeIdx = this.cycleMode(this.l1ModeIdx); this.renderScene(); })
          Button(this.colors[this.l1ColorIdx % this.colors.length]).fontSize(10).height(24).backgroundColor('#334155')
            .onClick(() => { this.l1ColorIdx = (this.l1ColorIdx + 1) % this.colors.length; this.renderScene(); })
          Text('x').fontSize(11)
          Slider({ value: this.l1X, min: 0, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.l1X = v; this.renderScene(); })
          Text('y').fontSize(11)
          Slider({ value: this.l1Y, min: 0, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.l1Y = v; this.renderScene(); })
        }.width('100%')
        Row({ space: 6 }) {
          Text('size').fontSize(11).width(42)
          Slider({ value: this.l1Size, min: 0.05, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.l1Size = v; this.renderScene(); })
          Text('rot').fontSize(11).width(30)
          Slider({ value: this.l1Rot, min: -180, max: 180, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.l1Rot = v; this.renderScene(); })
        }.width('100%')
        Row({ space: 6 }) {
          Text('feather').fontSize(11).width(42)
          Slider({ value: this.l1Feather, min: 0, max: 0.9, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.l1Feather = v; this.renderScene(); })
          Text('opacity').fontSize(11).width(48)
          Slider({ value: this.l1Opacity, min: 0, max: 1, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.l1Opacity = v; this.renderScene(); })
        }.width('100%')

        Row({ space: 6 }) {
          Button(`L2 ${this.modeName(this.l2ModeIdx)}`).fontSize(10).height(24).backgroundColor('#7c3aed')
            .onClick(() => { this.l2ModeIdx = this.cycleMode(this.l2ModeIdx); this.renderScene(); })
          Button(this.colors[this.l2ColorIdx % this.colors.length]).fontSize(10).height(24).backgroundColor('#334155')
            .onClick(() => { this.l2ColorIdx = (this.l2ColorIdx + 1) % this.colors.length; this.renderScene(); })
          Text('x').fontSize(11)
          Slider({ value: this.l2X, min: 0, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.l2X = v; this.renderScene(); })
          Text('y').fontSize(11)
          Slider({ value: this.l2Y, min: 0, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.l2Y = v; this.renderScene(); })
        }.width('100%')
        Row({ space: 6 }) {
          Text('size').fontSize(11).width(42)
          Slider({ value: this.l2Size, min: 0.05, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.l2Size = v; this.renderScene(); })
          Text('rot').fontSize(11).width(30)
          Slider({ value: this.l2Rot, min: -180, max: 180, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.l2Rot = v; this.renderScene(); })
        }.width('100%')
        Row({ space: 6 }) {
          Text('feather').fontSize(11).width(42)
          Slider({ value: this.l2Feather, min: 0, max: 0.9, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.l2Feather = v; this.renderScene(); })
          Text('opacity').fontSize(11).width(48)
          Slider({ value: this.l2Opacity, min: 0, max: 1, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.l2Opacity = v; this.renderScene(); })
        }.width('100%')

        Row({ space: 6 }) {
          Button(`L3 ${this.modeName(this.l3ModeIdx)}`).fontSize(10).height(24).backgroundColor('#7c3aed')
            .onClick(() => { this.l3ModeIdx = this.cycleMode(this.l3ModeIdx); this.renderScene(); })
          Button(this.colors[this.l3ColorIdx % this.colors.length]).fontSize(10).height(24).backgroundColor('#334155')
            .onClick(() => { this.l3ColorIdx = (this.l3ColorIdx + 1) % this.colors.length; this.renderScene(); })
          Text('x').fontSize(11)
          Slider({ value: this.l3X, min: 0, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.l3X = v; this.renderScene(); })
          Text('y').fontSize(11)
          Slider({ value: this.l3Y, min: 0, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.l3Y = v; this.renderScene(); })
        }.width('100%')

        Text(`Blend modes available from effectcraft_color::blend::BlendMode::ALL: ${this.modeNames.length}. Tap an L1/L2/L3 chip to cycle the mode (e.g. ${this.modeName(0)}, ${this.modeName(1)}, ${this.modeName(2)}).`)
          .fontSize(11).fontColor('#6b7280').width('100%')
        Text('Limitation: the ArkUI page drives effectcraft-color and effectcraft-geom on a bridge-composited layer stack; the render/export/text crates and the egui desktop UI are not part of this port. Not yet run on a physical HarmonyOS device.')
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
