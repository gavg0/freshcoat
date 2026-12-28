// Measures poster type the way CoreText sets it from the variable font, as fixtures for crates/ui/src/tests/poster.rs:
//   swift scripts/poster-widths.swift > crates/ui/src/tests/poster-widths.tsv
import CoreText
import Foundation

let file = URL(fileURLWithPath: "crates/ui/assets/fonts/Anybody-Variable.ttf") as CFURL
let base = (CTFontManagerCreateFontDescriptorsFromURL(file) as! [CTFontDescriptor])[0]
func axis(_ name: String) -> Int { name.utf8.reduce(0) { $0 << 8 | Int($1) } }

let texts = ["Sunset", "NIGHT", "Quiet Sun", "AVATAR To Wave", "Wallpapers", "17:35", "L\u{2019}\u{E9}t\u{E9} \u{E0} \u{C5}r\u{F8}", "2 h"]
for text in texts {
    for width in [50.0, 56, 61.3, 77, 90, 99, 100, 104, 118, 131.7, 150] {
        for size in [24.0, 104] {
            let axes = [axis("wdth"): width, axis("wght"): 900]
            let wanted = CTFontDescriptorCreateCopyWithAttributes(base, [kCTFontVariationAttribute: axes] as CFDictionary)
            let font = CTFontCreateWithFontDescriptor(wanted, size, nil)
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [.init(kCTFontAttributeName as String): font]))
            print(text, width, size, String(format: "%.3f", CTLineGetTypographicBounds(line, nil, nil, nil)), separator: "\t")
        }
    }
}
