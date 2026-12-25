import core from 'libmaterialcraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
  crates: string[];
  core: string;
}

interface ParamMeta {
  id: string;
  label: string;
}

interface PortMeta {
  id: string;
  label: string;
}

interface NodeMeta {
  id: string;
  label: string;
  description: string;
  category: string;
  inputs: PortMeta[];
  params: ParamMeta[];
}

interface BlendMeta {
  index: number;
  label: string;
}

interface Catalog {
  ok: boolean;
  node_count: number;
  nodes: NodeMeta[];
  blend_modes: BlendMeta[];
  patterns: string[];
  gradients: string[];
  views: string[];
  chain: string[];
}

interface TraceEntry {
  id: string;
  label: string;
  w: number;
  h: number;
}

interface Stats {
  height_min: number;
  height_max: number;
  roughness: number;
  metallic: number;
  size: number;
}

interface Used {
  pattern: string;
  gradient: string;
  view: string;
  nodes: string[];
}

interface RenderOut {
  ok: boolean;
  error?: string;
  preview_w: number;
  preview_h: number;
  cells: string[];
  trace: TraceEntry[];
  stats: Stats;
  used: Used;
  view: string;
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State status: string = '';
  @State infoLine: string = '';
  @State traceLine: string = '';
  @State usedLine: string = '';
  @State nodeCount: number = 0;
  @State patterns: string[] = [];
  @State patternIdx: number = 0;
  @State gradients: string[] = [];
  @State gradientIdx: number = 0;
  @State views: string[] = [];
  @State viewIdx: number = 0;
  @State blends: BlendMeta[] = [];
  @State blendIdx: number = 0;
  @State chainIds: string[] = [];
  @State chainLabels: string[] = [];
  @State nodeOn: boolean[] = [];

  @State frequency: number = 4;
  @State warp: number = 0.3;
  @State seed: number = 7;
  @State contrastV: number = 0.55;
  @State mid: number = 0.5;
  @State blurV: number = 1.5;
  @State normalIntensity: number = 2.5;
  @State hue: number = 0.5;
  @State saturation: number = 0.55;
  @State lightness: number = 0.55;
  @State emboss: number = 6;
  @State embossAngle: number = 0.15;
  @State blendOpacity: number = 0.55;
  @State sharpen: number = 1.0;
  @State roughness: number = 0.36;
  @State metallic: number = 0.55;
  @State azimuth: number = 35;
  @State elevation: number = 50;
  @State sun: number = 1.9;
  @State sky: number = 0.85;
  @State hasResult: boolean = false;

  private cells: string[] = [];
  private pw: number = 48;
  private ph: number = 48;
  private canvasReady: boolean = false;
  private canvasSize: number = 336;
  private cellPx: number = 7;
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
      this.nodeCount = c.node_count;
      this.patterns = c.patterns;
      this.gradients = c.gradients;
      this.views = c.views;
      this.blends = c.blend_modes;
      this.chainIds = c.chain;
      const labels: string[] = [];
      const on: boolean[] = [];
      for (let i = 0; i < c.chain.length; i++) {
        let label = c.chain[i];
        for (let k = 0; k < c.nodes.length; k++) {
          if (c.nodes[k].id === c.chain[i]) {
            label = c.nodes[k].label;
          }
        }
        labels.push(label);
        const id = c.chain[i];
        on.push(!(id === 'curve' || id === 'sharpen'));
      }
      this.chainLabels = labels;
      this.nodeOn = on;
      for (let i = 0; i < c.blend_modes.length; i++) {
        if (c.blend_modes[i].label === 'Overlay') {
          this.blendIdx = c.blend_modes[i].index;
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

  nodesJson(): string {
    const parts: string[] = [];
    for (let i = 0; i < this.chainIds.length; i++) {
      parts.push(`"${this.chainIds[i]}":${this.nodeOn[i] ? 'true' : 'false'}`);
    }
    return '{' + parts.join(',') + '}';
  }

  renderJson(): string {
    const pattern = this.cur(this.patterns, this.patternIdx, 'cells');
    const gradient = this.cur(this.gradients, this.gradientIdx, 'copper');
    const view = this.cur(this.views, this.viewIdx, 'lit');
    return `{"size":96,"preview":48,"pattern":"${pattern}","frequency":${this.frequency.toFixed(2)},"warp":${this.warp.toFixed(3)},` +
      `"seed":${this.seed.toFixed(0)},"nodes":${this.nodesJson()},"contrast":${this.contrastV.toFixed(3)},"mid":${this.mid.toFixed(3)},` +
      `"blur":${this.blurV.toFixed(2)},"normal_intensity":${this.normalIntensity.toFixed(2)},"gradient":"${gradient}",` +
      `"hue":${this.hue.toFixed(3)},"saturation":${this.saturation.toFixed(3)},"lightness":${this.lightness.toFixed(3)},` +
      `"emboss":${this.emboss.toFixed(2)},"emboss_angle":${this.embossAngle.toFixed(3)},"blend_opacity":${this.blendOpacity.toFixed(3)},` +
      `"blend_mode":${this.blendIdx.toFixed(0)},"sharpen":${this.sharpen.toFixed(2)},"roughness":${this.roughness.toFixed(3)},` +
      `"metallic":${this.metallic.toFixed(3)},"azimuth":${this.azimuth.toFixed(1)},"elevation":${this.elevation.toFixed(1)},` +
      `"sun":${this.sun.toFixed(2)},"sky":${this.sky.toFixed(2)},"view":"${view}"}`;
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
      const names: string[] = [];
      for (let i = 0; i < r.trace.length; i++) {
        names.push(r.trace[i].label);
      }
      this.traceLine = `node cook chain (${r.trace.length}): ` + names.join(' → ');
      this.infoLine = `${r.stats.size}×${r.stats.size} texels → ${r.preview_w}×${r.preview_h} preview · height ${r.stats.height_min}..${r.stats.height_max} · rough ${r.stats.roughness} · metal ${r.stats.metallic}`;
      this.usedLine = `pattern ${r.used.pattern} · gradient ${r.used.gradient} · view ${r.used.view}`;
      this.status = `materialcraft_nodes::NodeDefinition::cook via CookContext + materialcraft_core + craft_texture::Image (${this.nodeCount} upstream node definitions)`;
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

  toggleNode(i: number): void {
    const next: boolean[] = [];
    for (let k = 0; k < this.nodeOn.length; k++) {
      next.push(k === i ? !this.nodeOn[k] : this.nodeOn[k]);
    }
    this.nodeOn = next;
    this.render();
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('MaterialCraft')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text('Node-graph material workbench — upstream materialcraft-nodes / materialcraft-core')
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
            Text(this.traceLine).fontSize(10).fontColor('#7c2d12').width('100%')
            Text(this.usedLine).fontSize(10).fontColor('#334155').width('100%')
          }.width('100%').padding(8).backgroundColor('#f1f5f9').borderRadius(8)
        }
        Text(this.status).fontSize(10).fontColor('#1d4ed8').width('100%')
        Text('Touch / drag on the preview to move the light for the GGX lit view.')
          .fontSize(10).fontColor('#64748b').width('100%')

        Text('Node chain (toggle upstream materialcraft_nodes cooks)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.chainIds, (id: string, i: number) => {
            Button(this.chainLabels[i] !== undefined ? this.chainLabels[i] : id)
              .fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.nodeOn[i] ? '#b45309' : '#cbd5e1')
              .fontColor(this.nodeOn[i] ? '#ffffff' : '#0f172a')
              .onClick(() => { this.toggleNode(i); })
          }, (id: string) => id)
        }.width('100%')

        Text('Channel view').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.views, (v: string, i: number) => {
            Button(v).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.viewIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.viewIdx = i; this.render(); })
          }, (v: string) => v)
        }.width('100%')

        Text('Height source pattern (graph input field)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.patterns, (p: string, i: number) => {
            Button(p).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.patternIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.patternIdx = i; this.render(); })
          }, (p: string) => p)
        }.width('100%')

        Text('Gradient map palette (Gradient::eval)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.gradients, (g: string, i: number) => {
            Button(g).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.gradientIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.gradientIdx = i; this.render(); })
          }, (g: string) => g)
        }.width('100%')

        Text('Blend node mode (materialcraft_nodes::ops::BLEND_MODES)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.blends, (m: BlendMeta) => {
            Button(m.label).fontSize(10).height(24).margin({ right: 5, bottom: 4 })
              .backgroundColor(this.blendIdx === m.index ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.blendIdx = m.index; this.render(); })
          }, (m: BlendMeta) => `${m.index}`)
        }.width('100%')

        Row({ space: 6 }) {
          Text('frequency').fontSize(11).width(86)
          Slider({ value: this.frequency, min: 1, max: 12, step: 0.25 }).layoutWeight(1)
            .onChange((v: number) => { this.frequency = v; this.render(); })
          Text(this.frequency.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('warp').fontSize(11).width(86)
          Slider({ value: this.warp, min: 0, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.warp = v; this.render(); })
          Text(this.warp.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('seed').fontSize(11).width(86)
          Slider({ value: this.seed, min: 0, max: 99, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.seed = v; this.render(); })
          Text(this.seed.toFixed(0)).fontSize(11).width(40)
        }.width('100%')

        Text('Levels / Curve / Blur nodes').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Row({ space: 6 }) {
          Text('contrast').fontSize(11).width(86)
          Slider({ value: this.contrastV, min: 0.02, max: 1, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.contrastV = v; this.render(); })
          Text(this.contrastV.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('mid').fontSize(11).width(86)
          Slider({ value: this.mid, min: 0.1, max: 0.9, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.mid = v; this.render(); })
          Text(this.mid.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('blur').fontSize(11).width(86)
          Slider({ value: this.blurV, min: 0, max: 16, step: 0.1 }).layoutWeight(1)
            .onChange((v: number) => { this.blurV = v; this.render(); })
          Text(this.blurV.toFixed(1)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('sharpen').fontSize(11).width(86)
          Slider({ value: this.sharpen, min: 0, max: 10, step: 0.1 }).layoutWeight(1)
            .onChange((v: number) => { this.sharpen = v; this.render(); })
          Text(this.sharpen.toFixed(1)).fontSize(11).width(40)
        }.width('100%')

        Text('Normal / Gradient map / HSL / Emboss / Blend nodes').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Row({ space: 6 }) {
          Text('normal int.').fontSize(11).width(86)
          Slider({ value: this.normalIntensity, min: 0, max: 10, step: 0.1 }).layoutWeight(1)
            .onChange((v: number) => { this.normalIntensity = v; this.render(); })
          Text(this.normalIntensity.toFixed(1)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('hue').fontSize(11).width(86)
          Slider({ value: this.hue, min: 0, max: 1, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.hue = v; this.render(); })
          Text(this.hue.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('saturation').fontSize(11).width(86)
          Slider({ value: this.saturation, min: 0, max: 1, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.saturation = v; this.render(); })
          Text(this.saturation.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('lightness').fontSize(11).width(86)
          Slider({ value: this.lightness, min: 0, max: 1, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.lightness = v; this.render(); })
          Text(this.lightness.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('emboss').fontSize(11).width(86)
          Slider({ value: this.emboss, min: 0, max: 16, step: 0.2 }).layoutWeight(1)
            .onChange((v: number) => { this.emboss = v; this.render(); })
          Text(this.emboss.toFixed(1)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('emboss angle').fontSize(11).width(86)
          Slider({ value: this.embossAngle, min: 0, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.embossAngle = v; this.render(); })
          Text(this.embossAngle.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('blend opacity').fontSize(11).width(86)
          Slider({ value: this.blendOpacity, min: 0, max: 1, step: 0.02 }).layoutWeight(1)
            .onChange((v: number) => { this.blendOpacity = v; this.render(); })
          Text(this.blendOpacity.toFixed(2)).fontSize(11).width(40)
        }.width('100%')

        Text('Material & light (bridge GGX over upstream maps)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Row({ space: 6 }) {
          Text('roughness').fontSize(11).width(86)
          Slider({ value: this.roughness, min: 0.03, max: 1, step: 0.01 }).layoutWeight(1)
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
          Text('light azimuth').fontSize(11).width(86)
          Slider({ value: this.azimuth, min: 0, max: 360, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.azimuth = v; this.render(); })
          Text(this.azimuth.toFixed(0)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('light elev.').fontSize(11).width(86)
          Slider({ value: this.elevation, min: -30, max: 90, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.elevation = v; this.render(); })
          Text(this.elevation.toFixed(0)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('sun').fontSize(11).width(86)
          Slider({ value: this.sun, min: 0, max: 5, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.sun = v; this.render(); })
          Text(this.sun.toFixed(2)).fontSize(11).width(40)
        }.width('100%')
        Row({ space: 6 }) {
          Text('sky').fontSize(11).width(86)
          Slider({ value: this.sky, min: 0, max: 3, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.sky = v; this.render(); })
          Text(this.sky.toFixed(2)).fontSize(11).width(40)
        }.width('100%')

        Text('Limit: the ArkUI page cooks upstream materialcraft-nodes CPU nodes (Levels, Curve, Blur, Normal, Gradient map, HSL, Emboss, Blend, Sharpen) over a procedural source height field; the lit view uses a bridge-side GGX loop over the cooked normal/albedo maps. Graph editing, baking, export formats and the egui desktop UI are not part of this port. Not yet run on a physical HarmonyOS device.')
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
