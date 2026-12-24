import gc from 'libgridcraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream: string;
  crates: string[];
}

interface ValueItem {
  display: string;
  value: EvalResult;
}

interface EvalResult {
  ok: boolean;
  kind?: string;
  display?: string;
  error?: string;
  normalized?: string;
  number?: number;
  text?: string;
  bool?: boolean;
  cells?: number;
  rows?: number;
  cols?: number;
  grid?: ValueItem[][];
}

interface FormatResult {
  ok: boolean;
  text?: string;
  error?: string;
  numeric?: boolean;
  is_date?: boolean;
}

interface FnItem {
  name: string;
  signature: string;
  description: string;
  category: string;
}

interface FnResult {
  ok: boolean;
  total: number;
  matches: FnItem[];
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State cellsText: string = 'A1=10\nB1=2.5\nA2=hello\nA3=3.14159';
  @State formulaText: string = '=SUM(A1:B1)*2 & " " & UPPER(A2)';
  @State resultBig: string = '-';
  @State resultDetail: string = 'Tap Evaluate to run the Rust GridCraft calc engine';
  @State normalized: string = '';
  @State formatCode: string = '#,##0.00';
  @State formatValue: string = '1234567.891';
  @State formatResult: string = '-';
  @State fnQuery: string = 'LOOKUP';
  @State fnResult: string = '';

  aboutToAppear(): void {
    try {
      const info = JSON.parse(gc.version()) as VersionInfo;
      this.versionLine = `${info.bridge} ${info.version} · upstream ${info.upstream}`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    this.evaluate();
  }

  evaluate(): void {
    try {
      const raw: string = gc.evalFormula(this.cellsText, this.formulaText);
      const r = JSON.parse(raw) as EvalResult;
      if (r.ok) {
        this.resultBig = r.display !== undefined ? r.display : '';
        const kind: string = r.kind !== undefined ? r.kind : '?';
        const cells: number = r.cells !== undefined ? r.cells : 0;
        this.resultDetail = `kind: ${kind} · ${cells} input cell(s) loaded into the GridCraft Workbook`;
        this.normalized = r.normalized !== undefined ? r.normalized : '';
      } else {
        this.resultBig = 'ERROR';
        this.resultDetail = r.error !== undefined ? r.error : 'unknown error';
        this.normalized = '';
      }
    } catch (e) {
      this.resultBig = 'ERROR';
      this.resultDetail = 'NAPI call failed: ' + JSON.stringify(e);
      this.normalized = '';
    }
  }

  parseOnly(): void {
    try {
      const r = JSON.parse(gc.parseFormula(this.formulaText)) as EvalResult;
      if (r.ok) {
        this.normalized = r.normalized !== undefined ? r.normalized : '';
        this.resultDetail = 'Parsed by gridcraft-formula; canonical form shown above';
      } else {
        this.resultDetail = r.error !== undefined ? r.error : 'parse error';
      }
    } catch (e) {
      this.resultDetail = 'parse call failed';
    }
  }

  formatNumber(): void {
    try {
      const v: number = Number.parseFloat(this.formatValue);
      const r = JSON.parse(gc.formatNumber(this.formatCode, isNaN(v) ? 0 : v)) as FormatResult;
      this.formatResult = r.ok && r.text !== undefined ? r.text : ('error: ' + (r.error ?? ''));
    } catch (e) {
      this.formatResult = 'format call failed';
    }
  }

  searchFunctions(): void {
    try {
      const r = JSON.parse(gc.searchFunctions(this.fnQuery)) as FnResult;
      const lines: string[] = [];
      const items: FnItem[] = r.matches.slice(0, 8);
      for (const it of items) {
        lines.push(`${it.signature} [${it.category}] — ${it.description}`);
      }
      this.fnResult = `${r.total} functions in gridcraft-functions; ${r.matches.length} match "${this.fnQuery}":\n` + lines.join('\n');
    } catch (e) {
      this.fnResult = 'function search failed';
    }
  }

  build() {
    Scroll() {
      Column({ space: 10 }) {
        Text('GridCraft Core')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text(this.versionLine)
          .fontSize(12)
          .fontColor('#555555')
          .width('100%')

        Text('Workbook cells (ADDR=value per line)')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        TextArea({ text: this.cellsText, placeholder: 'A1=10\nB1=2.5' })
          .height(110)
          .fontSize(14)
          .onChange((v: string) => { this.cellsText = v; })

        Text('Formula')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        TextInput({ text: this.formulaText, placeholder: '=SUM(A1:B1)' })
          .fontSize(15)
          .onChange((v: string) => { this.formulaText = v; })

        Row({ space: 8 }) {
          Button('Evaluate (Rust calc)')
            .onClick(() => { this.evaluate(); })
          Button('Parse only')
            .backgroundColor('#6b7280')
            .onClick(() => { this.parseOnly(); })
        }

        Column({ space: 4 }) {
          Text(this.resultBig)
            .fontSize(30)
            .fontWeight(FontWeight.Bold)
            .maxLines(4)
            .width('100%')
          Text(this.resultDetail)
            .fontSize(12)
            .fontColor('#444444')
            .width('100%')
          if (this.normalized.length > 0) {
            Text('Normalized: ' + this.normalized)
              .fontSize(12)
              .fontColor('#1d4ed8')
              .width('100%')
          }
        }
        .padding(12)
        .borderRadius(10)
        .backgroundColor('#f3f4f6')
        .width('100%')

        Text('Number formatting (gridcraft-numfmt)')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        Row({ space: 8 }) {
          TextInput({ text: this.formatCode, placeholder: '#,##0.00' })
            .layoutWeight(3)
            .onChange((v: string) => { this.formatCode = v; })
          TextInput({ text: this.formatValue, placeholder: '1234.5' })
            .layoutWeight(2)
            .onChange((v: string) => { this.formatValue = v; })
          Button('Format')
            .onClick(() => { this.formatNumber(); })
        }
        Text('= ' + this.formatResult)
          .fontSize(18)
          .width('100%')

        Text('Function catalog (gridcraft-functions)')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        Row({ space: 8 }) {
          TextInput({ text: this.fnQuery, placeholder: 'LOOKUP' })
            .layoutWeight(1)
            .onChange((v: string) => { this.fnQuery = v; })
          Button('Search')
            .onClick(() => { this.searchFunctions(); })
        }
        if (this.fnResult.length > 0) {
          Text(this.fnResult)
            .fontSize(12)
            .fontColor('#333333')
            .width('100%')
        }
      }
      .padding(16)
      .width('100%')
    }
    .width('100%')
    .height('100%')
    .backgroundColor('#ffffff')
  }
}
