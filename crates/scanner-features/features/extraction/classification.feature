Feature: Document classification
  After text recognition, the engine names the kind of document from its text,
  its page shape and the recognition confidence. It runs on the device and
  gives the same answer for the same input.

  Scenario Outline: The words that name a document decide its type in every language
    Given a recognized page with these rows:
      | <title> |          |
      | <line>  | <amount> |
    When the engine classifies the document
    Then the document type is "<type>"

    Examples:
      | title                  | line                   | amount   | type     |
      | BON FISCAL             | PAINE                  | 4,50     | receipt  |
      | Kassenbon              | Brot                   | 2,50     | receipt  |
      | TICKET DE CAISSE       | CROISSANT              | 1,10     | receipt  |
      | FACTURA SIMPLIFICADA   | PAN                    | 0,90     | receipt  |
      | SCONTRINO              | PANE                   | 1,20     | receipt  |
      | RECEIPT                | TEA                    | 1.20     | receipt  |
      | FACTURA FISCALA        | Servicii               | 1.500,00 | invoice  |
      | Rechnung Nr. 17        | Beratung               | 1.000,00 | invoice  |
      | FACTURE N° 5           | Prestation             | 800,00   | invoice  |
      | FACTURA Nº 9           | Servicio               | 500,00   | invoice  |
      | FATTURA N. 3           | Consulenza             | 700,00   | invoice  |
      | INVOICE #1042          | Consulting             | 720.00   | invoice  |
      | CONTRACT DE INCHIRIERE | Articolul 1 Obiectul   |          | contract |
      | Mietvertrag            | § 1 Mietsache          |          | contract |
      | CONTRAT DE SERVICE     | Article 1 Durée        |          | contract |
      | CONTRATO               | Cláusula primera       |          | contract |
      | CONTRATTO DI LOCAZIONE | Articolo 1 Oggetto     |          | contract |
      | SERVICE AGREEMENT      | Article 1 Parties      |          | contract |

  Scenario: A card-sized page with contact details is a business card
    Given a recognized page with these rows:
      | Lucía García         |  |
      | Gerente              |  |
      | +34 612 345 678      |  |
      | lucia@ejemplo.es     |  |
      | www.ejemplo.es       |  |
    And the page is 1000 by 580 pixels
    When the engine classifies the document
    Then the document type is "businessCard"
    And the signals include "card-sized page"

  Scenario: A narrow, tall page with a column of amounts is a receipt
    Given a recognized page with these rows:
      | A1 | 2.50 |
      | B2 | 3.10 |
      | C3 | 5.60 |
    And the page is 400 by 1400 pixels
    When the engine classifies the document
    Then the document type is "receipt"
    And the signals include "narrow tall page"

  Scenario: Text read with low confidence is a handwritten note
    Given a recognized page with these rows:
      | cumpara lapte si oua |  |
      | suna la dentist      |  |
    And every word was recognized with confidence 0.4
    When the engine classifies the document
    Then the document type is "handwrittenNote"

  Scenario: A page without recognized text is "other"
    Given a recognized page without text
    When the engine classifies the document
    Then the document type is "other"
    And the classification confidence is 0
