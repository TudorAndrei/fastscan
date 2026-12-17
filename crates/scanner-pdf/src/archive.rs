//! PDF/A-2b parts: XMP metadata and the sRGB output intent.

use pdf_writer::types::OutputIntentSubtype;
use pdf_writer::writers::Catalog;
use pdf_writer::{Finish, Pdf, Ref, TextStr};
use scanner_core::ScannerError;

/// Compact sRGB IEC61966-2.1 ICC v2 profile (CC0; see `assets/README.md`).
static SRGB_ICC: &[u8] = include_bytes!("../assets/sRGB-v2-micro.icc");

/// Escapes text for XML element content.
fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 forbids most control characters.
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// XMP packet that declares PDF/A-2b and repeats the document information
/// entries, which PDF/A requires to match.
#[must_use]
pub fn xmp(title: Option<&str>, author: Option<&str>, producer: &str) -> String {
    let mut xmp = String::from(concat!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n",
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n",
        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n",
        "<rdf:Description rdf:about=\"\"",
        " xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\"",
        " xmlns:dc=\"http://purl.org/dc/elements/1.1/\"",
        " xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\">\n",
        "<pdfaid:part>2</pdfaid:part>\n",
        "<pdfaid:conformance>B</pdfaid:conformance>\n",
        "<dc:format>application/pdf</dc:format>\n",
    ));
    xmp.push_str("<pdf:Producer>");
    xmp.push_str(&xml_escape(producer));
    xmp.push_str("</pdf:Producer>\n");
    if let Some(title) = title {
        xmp.push_str("<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">");
        xmp.push_str(&xml_escape(title));
        xmp.push_str("</rdf:li></rdf:Alt></dc:title>\n");
    }
    if let Some(author) = author {
        xmp.push_str("<dc:creator><rdf:Seq><rdf:li>");
        xmp.push_str(&xml_escape(author));
        xmp.push_str("</rdf:li></rdf:Seq></dc:creator>\n");
    }
    xmp.push_str(concat!(
        "</rdf:Description>\n",
        "</rdf:RDF>\n",
        "</x:xmpmeta>\n",
        "<?xpacket end=\"r\"?>"
    ));
    xmp
}

/// Ids of the PDF/A objects that the catalog references.
#[derive(Debug, Clone, Copy)]
pub struct ArchiveRefs {
    /// XMP metadata stream.
    pub metadata: Ref,
    /// sRGB ICC profile stream.
    pub icc: Ref,
}

impl ArchiveRefs {
    /// Writes the XMP stream and the ICC profile.
    ///
    /// # Errors
    ///
    /// [`ScannerError::PdfGenerationFailed`] if ids run out.
    pub fn write(
        pdf: &mut Pdf,
        mut next_id: impl FnMut() -> Result<Ref, ScannerError>,
        xmp: &str,
    ) -> Result<Self, ScannerError> {
        let refs = Self {
            metadata: next_id()?,
            icc: next_id()?,
        };
        // PDF/A wants the metadata stream readable without filters.
        pdf.metadata(refs.metadata, xmp.as_bytes());
        pdf.icc_profile(refs.icc, SRGB_ICC)
            .n(3)
            .alternate()
            .device_rgb();
        Ok(refs)
    }

    /// Adds the metadata and the `GTS_PDFA1` sRGB output intent to the catalog.
    pub fn link(self, catalog: &mut Catalog<'_>) {
        catalog.metadata(self.metadata);
        let mut intents = catalog.output_intents();
        let mut intent = intents.push();
        intent
            .subtype(OutputIntentSubtype::PDFA)
            .output_condition_identifier(TextStr("sRGB IEC61966-2.1"))
            .registry_name(TextStr("http://www.color.org"))
            .info(TextStr("sRGB IEC61966-2.1"))
            .dest_output_profile(self.icc);
        intent.finish();
        intents.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xmp_escapes_markup_in_the_title() {
        let xmp = xmp(Some("A & <B>"), None, "fastscan");
        assert!(xmp.contains("A &amp; &lt;B&gt;"));
        assert!(xmp.contains("<pdfaid:part>2</pdfaid:part>"));
        assert!(!xmp.contains("dc:creator"));
    }

    #[test]
    fn icc_profile_is_an_rgb_display_profile() {
        assert_eq!(SRGB_ICC.get(12..20), Some(&b"mntrRGB "[..]));
    }
}
