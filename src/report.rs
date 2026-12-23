//! The report on a collection: every source table with its parts, as a page (.html) or a list for a
//! spreadsheet (.csv).

/// A cell of the report
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    /// A part that is there or not
    There(bool),
    /// Sorted by the number, shown as the text
    Number(u64, String),
    /// Something that is wanted but not there
    Missing(String),
}

impl Cell {
    fn text(&self) -> String {
        match self {
            Cell::Text(t) | Cell::Missing(t) => t.clone(),
            Cell::There(true) => tr!("yes", "ja").into(),
            Cell::There(false) => tr!("no", "nein").into(),
            Cell::Number(_, t) => t.clone(),
        }
    }
}

pub struct Report {
    pub title: String,
    /// Sums, shown above the table of the page
    pub summary: Vec<(String, String)>,
    pub head: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

fn html_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl Report {
    /// Semicolons and the mark at the start, as Excel expects them; numbers are written in full
    pub fn csv(&self) -> String {
        let field = |t: &str| if t.contains([';', '"', '\n', '\r']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.to_string() };
        let mut out = String::from("\u{feff}");
        out += &self.head.iter().map(|h| field(h)).collect::<Vec<_>>().join(";");
        out += "\r\n";
        for row in &self.rows {
            let cells: Vec<String> = row.iter().map(|c| if let Cell::Number(n, _) = c { n.to_string() } else { field(&c.text()) }).collect();
            out += &cells.join(";");
            out += "\r\n";
        }
        out
    }

    /// One page without other files. A click on a heading sorts, the field above filters
    pub fn html(&self) -> String {
        let mut out = format!(
            "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{}</title>\n<style>{CSS}</style></head><body>\n<h1>{}</h1>\n<dl>",
            crate::lang::get().code(),
            html_text(&self.title),
            html_text(&self.title)
        );
        for (k, v) in &self.summary {
            out += &format!("<div><dt>{}</dt><dd>{}</dd></div>", html_text(k), html_text(v));
        }
        out += &format!(
            "</dl>\n<p><input id=\"f\" type=\"search\" placeholder=\"Filter ...\"> <label><input id=\"m\" type=\"checkbox\"> {}</label> <span id=\"n\"></span></p>\n<div class=\"scroll\"><table><thead><tr>",
            tr!("only tables with missing parts", "nur Tische mit fehlenden Teilen")
        );
        for h in &self.head {
            out += &format!("<th>{}</th>", html_text(h));
        }
        out += "</tr></thead><tbody>\n";
        for row in &self.rows {
            out += "<tr>";
            for c in row {
                out += &match c {
                    Cell::Text(t) => format!("<td>{}</td>", html_text(t)),
                    Cell::There(true) => "<td class=\"y\">✔</td>".into(),
                    Cell::There(false) => "<td class=\"n\">–</td>".into(),
                    Cell::Number(n, t) => format!("<td class=\"r\" data-n=\"{n}\">{}</td>", html_text(t)),
                    Cell::Missing(t) if t.is_empty() => "<td></td>".into(),
                    Cell::Missing(t) => format!("<td class=\"x\">{}</td>", html_text(t)),
                };
            }
            out += "</tr>\n";
        }
        out += &format!("</tbody></table></div>\n<script>{JS}</script></body></html>\n");
        out
    }
}

const CSS: &str = "body{font:14px system-ui,sans-serif;margin:24px;background:#15191c;color:#dfe6e8}h1{font-size:22px;color:#1fe5ff}\
dl{display:flex;flex-wrap:wrap;gap:12px;margin:0 0 16px}dl div{border:1px solid #3a474c;border-radius:8px;padding:6px 14px}dt{font-size:12px;color:#9fb0b5}dd{margin:0;font-size:18px}\
input[type=search]{font:inherit;padding:5px 10px;border-radius:6px;border:1px solid #3a474c;background:#0d1113;color:inherit;width:260px}label{margin:0 14px}\
.scroll{overflow-x:auto}table{border-collapse:collapse;width:100%}th,td{padding:4px 9px;text-align:left;border-bottom:1px solid #2a3438;white-space:nowrap}\
th{background:#1f272b;cursor:pointer}tbody tr:hover{background:#1c2427}.y{color:#39f28b}.n{color:#74858b}.r{text-align:right}.x{color:#ff8a7a;white-space:normal;min-width:260px}\
@media print{body{background:#fff;color:#000}h1,.y,.n,.x{color:#000}th{background:#eee}p{display:none}}";

const JS: &str = "const b=document.querySelector('tbody'),f=document.getElementById('f'),m=document.getElementById('m'),n=document.getElementById('n'),R=[...b.rows];\
function show(){const q=f.value.toLowerCase();let c=0;for(const r of R){const v=r.textContent.toLowerCase().includes(q)&&(!m.checked||r.querySelector('.x'));r.hidden=!v;if(v)c++}n.textContent=c+' / '+R.length}\
f.oninput=m.onchange=show;show();\
document.querySelectorAll('th').forEach((h,i)=>{let d=1;h.onclick=()=>{const k=r=>r.cells[i].dataset.n;R.sort((x,y)=>d*(k(x)!==undefined?k(x)-k(y):x.cells[i].textContent.localeCompare(y.cells[i].textContent)));d=-d;b.append(...R)}})";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_and_html() {
        let r = Report {
            title: "Bericht <SS>".into(),
            summary: vec![("Tische".into(), "2".into())],
            head: vec!["Tisch".into(), "Größe".into(), "Wheel".into(), "Fehlt".into()],
            rows: vec![
                vec![Cell::Text("A; \"B\" & <C>".into()), Cell::Number(2048, "2 KB".into()), Cell::There(true), Cell::Missing(String::new())],
                vec![Cell::Text("D".into()), Cell::Number(1, "1 B".into()), Cell::There(false), Cell::Missing("ROM d.zip".into())],
            ],
        };
        let csv = r.csv();
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(lines[0], "\u{feff}Tisch;Größe;Wheel;Fehlt");
        assert!(lines[1].starts_with("\"A; \"\"B\"\" & <C>\";2048;"));
        assert!(lines[2].ends_with(";ROM d.zip"));
        assert_eq!((lines.len(), lines[3]), (4, ""));
        let html = r.html();
        assert!(html.contains("<h1>Bericht &lt;SS&gt;</h1>") && html.contains("A; &quot;B&quot; &amp; &lt;C&gt;"));
        assert_eq!((html.matches("class=\"x\"").count(), html.matches("<tr>").count()), (1, 3));
        assert!(html.contains("data-n=\"2048\">2 KB"));
    }
}
