//! Document classification on synthetic documents in the six supported languages.

use scanner_extract::{DocumentType, PageSize, classify};
use scanner_testkit::ocr::OcrPage;

fn receipt(lang: &str) -> OcrPage {
    let page = OcrPage::new(576.0);
    match lang {
        "ro" => page
            .line("PROFI ROM FOOD SRL")
            .line("CIF: RO 11588780")
            .line("BON FISCAL")
            .columns("APA MINERALA", "3,50 A")
            .columns("TOTAL LEI", "3,50")
            .columns("NUMERAR", "5,00")
            .columns("REST", "1,50"),
        "de" => page
            .line("EDEKA")
            .line("Kassenbon")
            .columns("Äpfel", "2,49 B")
            .columns("SUMME EUR", "2,49")
            .columns("Bar", "5,00")
            .columns("Rückgeld", "2,51"),
        "fr" => page
            .line("MONOPRIX")
            .line("TICKET DE CAISSE")
            .columns("CROISSANT", "1,10")
            .columns("TOTAL", "1,10")
            .columns("ESPECES", "2,00"),
        "es" => page
            .line("DIA")
            .line("FACTURA SIMPLIFICADA")
            .columns("PAN", "0,90")
            .columns("TOTAL", "0,90")
            .columns("EFECTIVO", "1,00"),
        "it" => page
            .line("COOP")
            .line("DOCUMENTO COMMERCIALE")
            .columns("PANE", "1,20")
            .columns("TOTALE", "1,20")
            .columns("CONTACTING", "2,00"),
        _ => page
            .line("CORNER SHOP")
            .line("RECEIPT")
            .columns("TEA", "1.20")
            .columns("TOTAL", "1.20")
            .columns("CASH", "2.00")
            .columns("CHANGE", "0.80"),
    }
}

fn invoice(lang: &str) -> OcrPage {
    let page = OcrPage::new(1240.0);
    match lang {
        "ro" => page
            .line("FACTURA FISCALA Seria ABC nr. 0042")
            .line("Furnizor: Exemplu SRL CIF RO1234567")
            .line("Cumparator: Client SA")
            .columns("Servicii consultanta 10 ore x 150,00", "1.500,00")
            .columns("TVA 19%", "285,00")
            .columns("Total de plata", "1.785,00")
            .line("IBAN RO49AAAA1B31007593840000"),
        "de" => page
            .line("Rechnung Nr. 2026-117")
            .line("Rechnungsdatum 18.12.2026")
            .line("USt-IdNr. DE123456789")
            .columns("Beratung", "1.000,00")
            .columns("MwSt 19%", "190,00")
            .columns("Gesamtbetrag", "1.190,00")
            .line("Zahlungsziel 14 Tage"),
        "fr" => page
            .line("FACTURE N° 2026-55")
            .line("SIRET 12345678900012")
            .columns("Prestation", "800,00")
            .columns("TVA 20%", "160,00")
            .columns("Total TTC", "960,00")
            .line("Date d'échéance 31/12/2026"),
        "es" => page
            .line("FACTURA Nº 77")
            .line("NIF B12345678")
            .columns("Servicio", "500,00")
            .columns("IVA 21%", "105,00")
            .columns("TOTAL", "605,00")
            .line("Vencimiento 15/01/2027"),
        "it" => page
            .line("FATTURA N. 12")
            .line("Partita IVA 01234567890")
            .columns("Consulenza", "700,00")
            .columns("IVA 22%", "154,00")
            .columns("Totale", "854,00")
            .line("Scadenza 31/01/2027"),
        _ => page
            .line("INVOICE #1042")
            .line("Bill to: Example Ltd")
            .columns("Consulting 8 h x 90.00", "720.00")
            .columns("VAT 20%", "144.00")
            .columns("Total due", "864.00")
            .line("Due date 2027-01-15"),
    }
}

fn contract(lang: &str) -> OcrPage {
    let page = OcrPage::new(1240.0);
    match lang {
        "ro" => page
            .line("CONTRACT DE PRESTARI SERVICII")
            .line("Articolul 1. Partile contractante")
            .line("Prezentul contract se incheie intre parti.")
            .line("Articolul 2. Obligatiile partilor"),
        "de" => page
            .line("Mietvertrag")
            .line("§ 1 Mietsache")
            .line("Die Parteien vereinbaren Folgendes.")
            .line("§ 2 Kündigung"),
        "fr" => page
            .line("CONTRAT DE SERVICE")
            .line("Article 1 Object")
            .line("Les parties conviennent de ce qui suit.")
            .line("Article 2 Résiliation"),
        "es" => page
            .line("CONTRATO DE ARRENDAMIENTO")
            .line("Cláusula primera")
            .line("Las partes acuerdan lo siguiente.")
            .line("Artículo 2 Obligaciones"),
        "it" => page
            .line("CONTRATTO DI LOCAZIONE")
            .line("Articolo 1 Oggetto")
            .line("Le parti convengono quanto segue.")
            .line("Articolo 2 Recesso"),
        _ => page
            .line("SERVICE AGREEMENT")
            .line("Article 1 Parties")
            .line("The parties hereby agree as follows.")
            .line("Article 2 Termination"),
    }
}

fn business_card(lang: &str) -> OcrPage {
    let (name, title) = match lang {
        "ro" => ("Ana Popescu", "Director Vânzări"),
        "de" => ("Jonas Weber", "Geschäftsführer"),
        "fr" => ("Claire Martin", "Directeur commercial"),
        "es" => ("Lucía García", "Gerente"),
        "it" => ("Marco Rossi", "Direttore tecnico"),
        _ => ("Jane Smith", "Senior Engineer"),
    };
    OcrPage::new(1000.0)
        .line(name)
        .line(title)
        .line("Exemplu Group")
        .line("+40 721 234 567")
        .line("jane@example.com")
        .line("www.example.com")
}

fn book(lang: &str) -> OcrPage {
    let (heading, sentence) = match lang {
        "ro" => (
            "Capitolul 3",
            "Era o dimineata senina si drumul spre sat parea mai lung ca oricand",
        ),
        "de" => (
            "Kapitel 3",
            "Es war in klarer Morgen und der Weg zum Dorf schien langer also sonst",
        ),
        "fr" => (
            "Chapitre 3",
            "Le matin etait clair et le chemin du village semblait plus long que jamais",
        ),
        "es" => (
            "Capítulo 3",
            "La manana era clara y el camino al pueblo parecia mas largo que nunca",
        ),
        "it" => (
            "Capitolo 3",
            "La mattina era limpida e la strada per il paese sembrava piu lunga del solito",
        ),
        _ => (
            "Chapter 3",
            "It was a clear morning and the road to the village seemed longer than ever",
        ),
    };
    let mut page = OcrPage::new(1240.0).line(heading);
    for _ in 0..16 {
        page = page.line(sentence);
    }
    page.line("42")
}

fn handwritten() -> OcrPage {
    OcrPage::new(1240.0)
        .line("cumpara lapte si oua")
        .line("suna la dentist")
        .confidence(0.42)
}

#[test]
fn classifies_each_type_in_every_supported_language() {
    for lang in ["ro", "de", "fr", "es", "it", "en"] {
        let cases = [
            (receipt(lang), DocumentType::Receipt),
            (invoice(lang), DocumentType::Invoice),
            (contract(lang), DocumentType::Contract),
            (business_card(lang), DocumentType::BusinessCard),
            (book(lang), DocumentType::Book),
        ];
        for (page, want) in cases {
            let ocr = page.build();
            let size = PageSize {
                width: page.width(),
                height: page.height().max(page.width() * 0.58),
            };
            let got = classify(std::slice::from_ref(&ocr), Some(size));
            assert_eq!(got.document_type, want, "{lang}: {:#?}", got.signals);
            assert!(got.confidence > 0.5, "{lang} {want:?}: {}", got.confidence);
        }
    }
}

#[test]
fn low_recognition_confidence_points_to_handwriting() {
    let got = classify(&[handwritten().build()], None);
    assert_eq!(got.document_type, DocumentType::HandwrittenNote);
}

#[test]
fn a_tall_narrow_page_with_amounts_is_a_receipt_even_without_words() {
    let page = OcrPage::new(400.0)
        .columns("A1", "2.50")
        .columns("B2", "3.10")
        .columns("C3", "5.60");
    let size = PageSize {
        width: 400.0,
        height: 1400.0,
    };
    let got = classify(&[page.build()], Some(size));
    assert_eq!(got.document_type, DocumentType::Receipt);
    assert!(got.signals.iter().any(|s| s.cue == "narrow tall page"));
}

#[test]
fn a_document_without_cues_is_other() {
    let page = OcrPage::new(1240.0)
        .line("Concert in the park")
        .line("Saturday evening");
    let got = classify(&[page.build()], None);
    assert_eq!(got.document_type, DocumentType::Other);
    let empty = classify(&[], None);
    assert_eq!(empty.document_type, DocumentType::Other);
    assert!(empty.confidence.abs() < f32::EPSILON);
}
