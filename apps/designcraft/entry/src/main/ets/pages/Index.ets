import dc from 'libdesigncraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
  crates: string[];
  core: string;
}

interface SwatchInfo {
  hex: string;
  rgb: number[];
}

interface Catalog {
  shapes: string[];
  artboards: string[];
  swatches: SwatchInfo[];
}

interface ArtboardOut {
  name: string;
  w: number;
  h: number;
}

interface GridOut {
  cols: number;
  rows: number;
  margin: number;
  gutter: number;
  cell_w: number;
  cell_h: number;
  span: number;
}

interface ItemOut {
  index: number;
  row: number;
  col: number;
  span: number;
  rect: RectNum;
  bbox: RectNum;
  outline: number[][];
  fill: string;
  rgb: number[];
}

interface RectNum {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface GuideOut {
  name: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

interface LayoutResult {
  ok: boolean;
  error?: string;
  tag: string;
  artboard: ArtboardOut;
  grid: GridOut;
  items: ItemOut[];
  guides: GuideOut[];
  bounds: RectNum;
  hex: HexOut;
}

interface HexOut {
  base: string;
  end: string;
  complement: string;
}

interface PaletteResult {
  ok: boolean;
  base: string;
  complement: string;
  invert: string;
  swatches: SwatchInfo[];
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State status: string = '';
  @State shapeNames: string[] = [];
  @State shapeIdx: number = 0;
  @State boardNames: string[] = [];
  @State boardIdx: number = 1;
  @State paletteHex: string[] = [];
  @State colorIdx: number = 0;
  @State endIdx: number = 1;

  @State cols: number = 3;
  @State rows: number = 2;
  @State span: number = 1;
  @State marginV: number = 16;
  @State gutter: number = 8;
  @State rotDeg: number = 0;
  @State scaleV: number = 1;

  @State gridLine: string = '';
  @State swatchLine: string = '';
  @State hasResult: boolean = false;

  private items: ItemOut[] = [];
  private guides: GuideOut[] = [];
  private bw: number = 240;
  private bh: number = 240;
  private canvasReady: boolean = false;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);
  private cw: number = 300;
  private ch: number = 200;

  aboutToAppear(): void {
    try {
      const v = JSON.parse(dc.version()) as VersionInfo;
      this.versionLine = `${v.bridge} ${v.version} · upstream ${v.upstream_tag} · ${v.crates.join(', ')}`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    try {
      const c = JSON.parse(dc.catalog()) as Catalog;
      this.shapeNames = c.shapes;
      this.boardNames = c.artboards;
      const ph: string[] = [];
      for (let i = 0; i < c.swatches.length; i++) {
        ph.push(c.swatches[i].hex);
      }
      this.paletteHex = ph;
    } catch (e) {
      this.status = 'catalog query failed';
    }
    this.render();
  }

  num(v: number): string {
    return v.toFixed(2);
  }

  render(): void {
    try {
      const shape = this.shapeNames.length > 0 ? this.shapeNames[this.shapeIdx % this.shapeNames.length] : 'rounded';
      const board = this.boardNames.length > 0 ? this.boardNames[this.boardIdx % this.boardNames.length] : 'classic';
      const base = this.paletteHex.length > 0 ? this.paletteHex[this.colorIdx % this.paletteHex.length] : '#3b82f6';
      const end = this.paletteHex.length > 0 ? this.paletteHex[this.endIdx % this.paletteHex.length] : '#22d3ee';
      const args = `{"artboard":"${board}","artboard_h":240,"cols":${this.cols.toFixed(0)},"rows":${this.rows.toFixed(0)},` +
        `"span":${this.span.toFixed(0)},"margin":${this.num(this.marginV)},"gutter":${this.num(this.gutter)},` +
        `"rotation":${this.num(this.rotDeg)},"scale":${this.num(this.scaleV)},"shape":"${shape}",` +
        `"color":"${base}","color_end":"${end}"}`;
      const r = JSON.parse(dc.layout(args)) as LayoutResult;
      if (!r.ok) {
        this.status = 'layout error: ' + (r.error !== undefined ? r.error : '?');
        return;
      }
      this.items = r.items;
      this.guides = r.guides;
      this.bw = r.artboard.w;
      this.bh = r.artboard.h;
      this.hasResult = true;
      this.gridLine = `${r.artboard.name} ${r.artboard.w}×${r.artboard.h} · grid ${r.grid.cols}×${r.grid.rows} · cell ${r.grid.cell_w}×${r.grid.cell_h} · ` +
        `margin ${r.grid.margin} · gutter ${r.grid.gutter} · ${r.items.length} cards · base ${r.hex.base} → ${r.hex.end} (complement ${r.hex.complement})`;
      this.status = `designcraft_geom::{Rect, Affine::rotate/scale, BezPath} + designcraft_color::Color::lerp (${r.tag})`;
      this.drawLayout();
      this.palette(base);
    } catch (e) {
      this.status = 'NAPI layout failed';
    }
  }

  palette(base: string): void {
    try {
      const r = JSON.parse(dc.palette(`{"color":"${base}","count":6}`)) as PaletteResult;
      if (!r.ok) {
        return;
      }
      const parts: string[] = [];
      for (let i = 0; i < r.swatches.length; i++) {
        parts.push(r.swatches[i].hex);
      }
      this.swatchLine = `harmony from ${r.base}: complement ${r.complement} · invert ${r.invert} · swatches ${parts.join(' ')}`;
    } catch (e) {
      this.swatchLine = 'palette failed';
    }
  }

  drawLayout(): void {
    if (!this.canvasReady) {
      return;
    }
    try {
      this.ctx.fillStyle = '#f8fafc';
      this.ctx.fillRect(0, 0, this.cw, this.ch);
      const pad = 10;
      const s = Math.min((this.cw - pad * 2) / Math.max(1, this.bw), (this.ch - pad * 2) / Math.max(1, this.bh));
      const ox = (this.cw - this.bw * s) / 2;
      const oy = (this.ch - this.bh * s) / 2;
      this.ctx.strokeStyle = '#cbd5e1';
      this.ctx.lineWidth = 1;
      this.ctx.strokeRect(ox, oy, this.bw * s, this.bh * s);
      for (let g = 0; g < this.guides.length; g++) {
        const gd = this.guides[g];
        this.ctx.strokeStyle = gd.name === 'margin' ? '#94a3b8' : '#e2e8f0';
        if (gd.name === 'margin') {
          this.ctx.strokeRect(ox + gd.x * s, oy + gd.y * s, gd.w * s, gd.h * s);
        } else if (gd.w === 0) {
          this.ctx.beginPath();
          this.ctx.moveTo(ox + gd.x * s, oy + gd.y * s);
          this.ctx.lineTo(ox + gd.x * s, oy + (gd.y + gd.h) * s);
          this.ctx.stroke();
        } else {
          this.ctx.beginPath();
          this.ctx.moveTo(ox + gd.x * s, oy + gd.y * s);
          this.ctx.lineTo(ox + (gd.x + gd.w) * s, oy + gd.y * s);
          this.ctx.stroke();
        }
      }
      for (let i = 0; i < this.items.length; i++) {
        const it = this.items[i];
        const pts = it.outline;
        if (pts.length < 3) {
          continue;
        }
        this.ctx.fillStyle = it.fill;
        this.ctx.beginPath();
        this.ctx.moveTo(ox + pts[0][0] * s, oy + pts[0][1] * s);
        for (let k = 1; k < pts.length; k++) {
          this.ctx.lineTo(ox + pts[k][0] * s, oy + pts[k][1] * s);
        }
        this.ctx.closePath();
        this.ctx.fill();
        this.ctx.strokeStyle = '#0f172a';
        this.ctx.lineWidth = 1;
        this.ctx.stroke();
      }
    } catch (e) {
      // canvas not ready
    }
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('DesignCraft Core')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text(this.versionLine)
          .fontSize(11)
          .fontColor('#555555')
          .width('100%')

        Canvas(this.ctx)
          .width(300)
          .height(200)
          .backgroundColor('#f8fafc')
          .borderRadius(4)
          .onReady(() => {
            this.canvasReady = true;
            this.drawLayout();
          })
        if (this.hasResult) {
          Column({ space: 2 }) {
            Text(this.gridLine).fontSize(11).fontColor('#0f172a').width('100%')
            Text(this.swatchLine).fontSize(10).fontColor('#334155').width('100%')
          }.width('100%').padding(8).backgroundColor('#f1f5f9').borderRadius(8)
        }
        Text(this.status).fontSize(11).fontColor('#1d4ed8').width('100%')

        Text('Card shape (designcraft_geom::BezPath outlines)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.shapeNames, (name: string, i: number) => {
            Button(name).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.shapeIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.shapeIdx = i; this.render(); })
          }, (name: string) => name)
        }.width('100%')

        Text('Artboard').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.boardNames, (name: string, i: number) => {
            Button(name).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.boardIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.boardIdx = i; this.render(); })
          }, (name: string) => name)
        }.width('100%')

        Text('Gradient start (designcraft_color::Color::lerp)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.paletteHex, (hex: string, i: number) => {
            Button(hex).fontSize(10).height(24).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.colorIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.colorIdx = i; this.render(); })
          }, (hex: string) => hex)
        }.width('100%')
        Text('Gradient end').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.paletteHex, (hex: string, i: number) => {
            Button(hex).fontSize(10).height(24).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.endIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.endIdx = i; this.render(); })
          }, (hex: string) => hex)
        }.width('100%')

        Row({ space: 6 }) {
          Text('columns').fontSize(11).width(78)
          Slider({ value: this.cols, min: 1, max: 8, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.cols = v; this.span = Math.min(this.span, v); this.render(); })
          Text(this.cols.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('rows').fontSize(11).width(78)
          Slider({ value: this.rows, min: 1, max: 6, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.rows = v; this.render(); })
          Text(this.rows.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('span').fontSize(11).width(78)
          Slider({ value: this.span, min: 1, max: this.cols, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.span = v; this.render(); })
          Text(this.span.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('margin').fontSize(11).width(78)
          Slider({ value: this.marginV, min: 0, max: 48, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.marginV = v; this.render(); })
          Text(this.marginV.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('gutter').fontSize(11).width(78)
          Slider({ value: this.gutter, min: 0, max: 24, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.gutter = v; this.render(); })
          Text(this.gutter.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('rotation°').fontSize(11).width(78)
          Slider({ value: this.rotDeg, min: -45, max: 45, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.rotDeg = v; this.render(); })
          Text(this.rotDeg.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('scale').fontSize(11).width(78)
          Slider({ value: this.scaleV, min: 0.5, max: 1.6, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.scaleV = v; this.render(); })
          Text(this.scaleV.toFixed(2)).fontSize(11).width(44)
        }.width('100%')

        Text('Limitation: the ArkUI page drives designcraft-color and designcraft-geom on a bridge-built grid layout; the document/compose/render crates and the egui desktop UI are not part of this port. Not yet run on a physical HarmonyOS device.')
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
