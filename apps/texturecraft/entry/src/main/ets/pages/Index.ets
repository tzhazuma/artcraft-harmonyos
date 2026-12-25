import core from 'libtexturecraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
  crates: string[];
  core: string;
}

interface BlendMeta {
  id: string;
  label: string;
}

interface CurveMeta {
  id: string;
  label: string;
}

interface Catalog {
  ok: boolean;
  noise: string[];
  patterns: string[];
  palettes: string[];
  views: string[];
  blend_modes: BlendMeta[];
  curves: CurveMeta[];
}

interface Stats {
  height_min: number;
  height_max: number;
  height_mean: number;
  normal_peak: number;
  lit_peak: number[];
  work: number;
}

interface Used {
  blend: string;
  curve: string;
  palette: string;
  view: string;
  noise: string;
  pattern: string;
  easing: string;
}

interface RenderOut {
  ok: boolean;
  error?: string;
  preview_w: number;
  preview_h: number;
  cells: string[];
  stats: Stats;
  used: Used;
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State status: string = '';
  @State infoLine: string = '';
  @State usedLine: string = '';
  @State patterns: string[] = [];
  @State patternIdx: number = 0;
  @State noises: string[] = [];
  @State noiseIdx: number = 0;
  @State palettes: string[] = [];
  @State paletteIdx: number = 0;
  @State views: string[] = [];
  @State viewIdx: number = 0;
  @State curves: CurveMeta[] = [];
  @State curveIdx: number = 0;
  @State blends: string[] = [];
  @State blendIdx: number = 3;

  @State scaleV: number = 4;
  @State octaves: number = 4;
  @State seed: number = 42;
  @State blendAmount: number = 0.65;
  @State balance: number = 0.5;
  @State contrastV: number = 0.0;
  @State invertV: boolean = false;
  @State normalIntensity: number = 12;
  @State roughness: number = 0.5;
  @State metallic: number = 0.0;
  @State azimuth: number = 35;
  @State elevation: number = 50;
  @State sun: number = 1.05;
  @State sky: number = 0.38;
  @State hasResult: boolean = false;

  private cells: string[] = [];
  private pw: number = 42;
  private ph: number = 42;
  private canvasReady: boolean = false;
  private canvasSize: number = 336;
  private cellPx: number = 8;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);

  aboutToAppear(): void {
    try {
      const v = JSON.parse(core.version()) as VersionInfo;
      this.versionLine = `${v.bridge} ${v.version} · upstream ${v.upstream_tag} (${v.upstream_commit.slice(0, 12)}) · ${v.crates.join(', ')}`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    try {
      const c = JSON.parse(core.catalog()) as Catalog;
      this.patterns = c.patterns;
      this.noises = c.noise;
      this.palettes = c.palettes;
      this.views = c.views;
      this.curves = c.curves;
      const keep: string[] = ['Normal', 'Multiply', 'Screen', 'Overlay', 'SoftLight', 'HardLight', 'LinearDodge', 'Subtract',
        'Difference', 'Darken', 'Lighten', 'ColorDodge', 'ColorBurn', 'Tint', 'Saturation', 'Value', 'LinearBurn', 'PinLight'];
      const ids: string[] = [];
      for (let i = 0; i < c.blend_modes.length; i++) {
        for (let k = 0; k < keep.length; k++) {
          if (c.blend_modes[i].id === keep[k]) {
            ids.push(c.blend_modes[i].id);
          }
        }
      }
      this.blends = ids;
      this.blendIdx = 0;
      for (let i = 0; i < ids.length; i++) {
        if (ids[i] === 'Overlay') {
          this.blendIdx = i;
        }
      }
    } catch (e) {
      this.status = 'catalog query failed';
    }
    this.render();
  }

  cur(list: string[], idx: number, fallback: string): string {
    return list.length > 0 ? list[idx % list.length] : fallback;
  }

  renderJson(): string {
    const noise = this.cur(this.noises, this.noiseIdx, 'fbm_perlin');
    const pattern = this.cur(this.patterns, this.patternIdx, 'clouds');
    const palette = this.cur(this.palettes, this.paletteIdx, 'lava');
    const view = this.cur(this.views, this.viewIdx, 'lit');
    const blend = this.cur(this.blends, this.blendIdx, 'Overlay');
    const curve = this.curves.length > 0 ? this.curves[this.curveIdx % this.curves.length].id : 'Ease';
    return `{"work":96,"preview":42,"noise":"${noise}","pattern":"${pattern}","scale":${this.scaleV.toFixed(2)},` +
      `"octaves":${this.octaves.toFixed(0)},"seed":${this.seed.toFixed(0)},"blend":"${blend}","blend_amount":${this.blendAmount.toFixed(3)},` +
      `"curve":"${curve}","palette":"${palette}","balance":${this.balance.toFixed(3)},"contrast":${this.contrastV.toFixed(3)},"invert":${this.invertV},` +
      `"normal_intensity":${this.normalIntensity.toFixed(2)},"roughness":${this.roughness.toFixed(3)},"metallic":${this.metallic.toFixed(3)},` +
      `"azimuth":${this.azimuth.toFixed(1)},"elevation":${this.elevation.toFixed(1)},"sun":${this.sun.toFixed(2)},"sky":${this.sky.toFixed(2)},"view":"${view}"}`;
  }

  render(): void {
    try {
      const r = JSON.parse(core.render(this.renderJson())) as RenderOut;
      if (!r.ok) {
        this.status = 'render error: ' + (r.error !== undefined ? r.error : '?');
        return;
      }
      this.cells = r.cells;
      this.pw = r.preview_w;
      this.ph = r.preview_h;
      this.cellPx = this.canvasSize / Math.max(1, this.pw);
      this.hasResult = true;
      this.infoLine = `${r.stats.work}×${r.stats.work} Rust texels → ${r.preview_w}×${r.preview_h} preview · height ${r.stats.height_min}..${r.stats.height_max} (mean ${r.stats.height_mean}) · normal peak ${r.stats.normal_peak}`;
      this.usedLine = `pattern ${r.used.pattern} · noise ${r.used.noise} · blend ${r.used.blend} · curve ${r.used.curve} · palette ${r.used.palette} · view ${r.used.view}`;
      this.status = `texel::noise + core::blend3/mix3/shape_gray/ramp/CurvePreset/HeightToNormal/StylizedShading::shade`;
      this.drawPreview();
    } catch (e) {
      this.status = 'NAPI render failed';
    }
  }

  drawPreview(): void {
    if (!this.canvasReady) {
      return;
    }
    try {
      this.ctx.fillStyle = '#0b1220';
      this.ctx.fillRect(0, 0, this.canvasSize, this.canvasSize);
      const cell = this.cellPx;
      const w = Math.floor(cell);
      for (let y = 0; y < this.ph; y++) {
        for (let x = 0; x < this.pw; x++) {
          const idx = y * this.pw + x;
          if (idx < this.cells.length) {
            this.ctx.fillStyle = this.cells[idx];
            this.ctx.fillRect(x * cell, y * cell, w + 1, w + 1);
          }
        }
      }
    } catch (e) {
      // canvas not ready
    }
  }

  touchLight(x: number, y: number): void {
    const tx = Math.max(0, Math.min(this.canvasSize, x));
    const ty = Math.max(0, Math.min(this.canvasSize, y));
    this.azimuth = Math.round((tx / this.canvasSize) * 360);
    this.elevation = Math.round(90 - (ty / this.canvasSize) * 120);
    this.render();
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('TextureCraft')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text('Procedural material workbench — upstream texturecraft-texel / texturecraft-core')
          .fontSize(12)
          .fontColor('#475569')
          .width('100%')
        Text(this.versionLine)
          .fontSize(10)
          .fontColor('#555555')
          .width('100%')

        Canvas(this.ctx)
          .width(336)
          .height(336)
          .backgroundColor('#0b1220')
          .borderRadius(6)
          .onReady(() => {
            this.canvasReady = true;
            this.drawPreview();
          })
          .onTouch((event: TouchEvent) => {
            if (event.touches.length > 0) {
              this.touchLight(event.touches[0].x, event.touches[0].y);
            }
          })
        if (this.hasResult) {
          Column({ space: 3 }) {
            Text(this.infoLine).fontSize(11).fontColor('#0f172a').width('100%')
            Text(this.usedLine).fontSize(10).fontColor('#334155').width('100%')
          }.width('100%').padding(8).backgroundColor('#f1f5f9').borderRadius(8)
        }
        Text(this.status).fontSize(10).fontColor('#1d4ed8').width('100%')
        Text('Touch / drag on the preview to move the sun (azimuth ↔, elevation ↕) — StylizedShading::shade re-evaluates every texel.')
          .fontSize(10).fontColor('#64748b').width('100%')

        Text('Channel view (StylizedShading / HeightToNormal / ramp outputs)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.views, (v: string, i: number) => {
            Button(v).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.viewIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.viewIdx = i; this.render(); })
          }, (v: string) => v)
        }.width('100%')

        Text('Pattern field (texel::noise)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.patterns, (p: string, i: number) => {
            Button(p).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.patternIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.patternIdx = i; this.render(); })
          }, (p: string) => p)
        }.width('100%')

        Text('Noise base (texel::noise::{perlin,value,worley,cellular,fbm})').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.noises, (n: string, i: number) => {
            Button(n).fontSize(10).height(24).margin({ right: 5, bottom: 4 })
              .backgroundColor(this.noiseIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.noiseIdx = i; this.render(); })
          }, (n: string) => n)
        }.width('100%')

        Text('Detail blend mode (core::blend::blend3 + mix3)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.blends, (b: string, i: number) => {
            Button(b).fontSize(10).height(24).margin({ right: 5, bottom: 4 })
              .backgroundColor(this.blendIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.blendIdx = i; this.render(); })
          }, (b: string) => b)
        }.width('100%')
        Row({ space: 6 }) {
          Text('blend amount').fontSize(11).width(86)
          Slider({ value: this.blendAmount, min: 0, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.blendAmount = v; this.render(); })
          Text(this.blendAmount.toFixed(2)).fontSize(11).width(40)
        }.width('100%')

        Text('Palette (core::gradient_input::ramp) & Curve (CurvePreset::at)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.palettes, (p: string, i: number) => {
            Button(p).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.paletteIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.paletteIdx = i; this.render(); })
          }, (p: string) => p)
        }.width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.curves, (c: CurveMeta, i: number) => {
            Button(c.id).fontSize(10).height(24).margin({ right: 5, bottom: 4 })
              .backgroundColor(this.curveIdx === i ? '#4338ca' : '#94a3b8')
              .onClick(() => { this.curveIdx = i; this.render(); })
          }, (c: CurveMeta) => c.id)
        }.width('100%')

        Row({ space: 6 }) {
          Text('scale / freq').fontSize(11).width(86)
          Slider({ value: this.scaleV, min: 1, max: 14, step: 0.25 }).layoutWeight(1)
            .onChange((v: number) => { this.scaleV = v; this.render(); })
          Text(this.scaleV.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('octaves').fontSize(11).width(86)
          Slider({ value: this.octaves, min: 1, max: 8, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.octaves = v; this.render(); })
          Text(this.octaves.toFixed(0)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('seed').fontSize(11).width(86)
          Slider({ value: this.seed, min: 0, max: 999, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.seed = v; this.render(); })
          Text(this.seed.toFixed(0)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('balance').fontSize(11).width(86)
          Slider({ value: this.balance, min: 0.2, max: 0.8, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.balance = v; this.render(); })
          Text(this.balance.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('contrast').fontSize(11).width(86)
          Slider({ value: this.contrastV, min: 0, max: 0.95, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.contrastV = v; this.render(); })
          Text(this.contrastV.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 8 }) {
          Text('invert height (shape_gray)').fontSize(11)
          Button(this.invertV ? 'ON' : 'OFF').fontSize(11).height(26)
            .backgroundColor(this.invertV ? '#0f766e' : '#94a3b8')
            .onClick(() => { this.invertV = !this.invertV; this.render(); })
        }.width('100%')

        Text('Material & light (HeightToNormal + StylizedShading::shade)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Row({ space: 6 }) {
          Text('normal int.').fontSize(11).width(86)
          Slider({ value: this.normalIntensity, min: 0, max: 50, step: 0.5 }).layoutWeight(1)
            .onChange((v: number) => { this.normalIntensity = v; this.render(); })
          Text(this.normalIntensity.toFixed(1)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('roughness').fontSize(11).width(86)
          Slider({ value: this.roughness, min: 0.05, max: 1, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.roughness = v; this.render(); })
          Text(this.roughness.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('metallic').fontSize(11).width(86)
          Slider({ value: this.metallic, min: 0, max: 1, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.metallic = v; this.render(); })
          Text(this.metallic.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('sun azimuth').fontSize(11).width(86)
          Slider({ value: this.azimuth, min: 0, max: 360, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.azimuth = v; this.render(); })
          Text(this.azimuth.toFixed(0)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('sun elev.').fontSize(11).width(86)
          Slider({ value: this.elevation, min: -30, max: 90, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.elevation = v; this.render(); })
          Text(this.elevation.toFixed(0)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('sun intensity').fontSize(11).width(86)
          Slider({ value: this.sun, min: 0, max: 3, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.sun = v; this.render(); })
          Text(this.sun.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('sky').fontSize(11).width(86)
          Slider({ value: this.sky, min: 0, max: 1.5, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.sky = v; this.render(); })
          Text(this.sky.toFixed(2)).fontSize(11).width(40)
        }.width('100%')

        Text('Limit: the ArkUI page drives upstream texturecraft-texel noise + texturecraft-core blend/gradient/curve/height-to-normal/StylizedShading on a procedurally generated height field; the paint/brush, bake, render and engine crates and the egui desktop UI are not part of this port. Not yet run on a physical HarmonyOS device.')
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
