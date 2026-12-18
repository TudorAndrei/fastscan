Feature: Receipt data extraction
  The engine reads the fields of a receipt from its recognized text: merchant,
  tax id, date, time, currency, totals, tax lines, payment method and items.
  Every value keeps the boxes of the words it was read from and a confidence.

  Scenario: A Romanian fiscal receipt
    Given a recognized page with these rows:
      | MEGA IMAGE SRL                 |        |
      | STR. AVIATORILOR 10, BUCURESTI |        |
      | CIF: RO 6719278                |        |
      | BON FISCAL                     |        |
      | 2,000 BUC x 4,50               |        |
      | PAINE ALBA                     | 9,00 A |
      | LAPTE                          | 6,49 B |
      | SUBTOTAL                       | 15,49  |
      | TOTAL LEI                      | 15,49  |
      | TOTAL TVA                      | 1,98   |
      | TVA A 19,00%                   | 1,44   |
      | TVA B 9,00%                    | 0,54   |
      | CARD                           | 15,49  |
      | DATA: 18.12.2026 ORA: 14:05    |        |
    When the engine reads the receipt
    Then the merchant is "MEGA IMAGE SRL"
    And the tax id is "RO6719278"
    And the date is "2026-12-18"
    And the time is "14:05"
    And the currency is "RON"
    And the subtotal is "15.49"
    And the total is "15.49"
    And the payment method is "card"
    And the tax lines are:
      | label | rate | amount |
      | A     | 19   | 1.44   |
      | B     | 9    | 0.54   |
    And the items are:
      | description | quantity | unit price | amount |
      | PAINE ALBA  | 2        | 4.50       | 9.00   |
      | LAPTE       |          |            | 6.49   |

  Scenario: A German receipt with a VAT table, paid in cash
    Given a recognized page with these rows:
      | REWE Markt GmbH          |        |
      | Brot 2 x 1,50            | 3,00 A |
      | Milch                    | 1,19 B |
      | SUMME EUR                | 4,19   |
      | Geg. Bar EUR             | 5,00   |
      | Rückgeld EUR             | 0,81   |
      | MwSt Netto Steuer Brutto |        |
      | A 19% 2,52 0,48 3,00     |        |
      | B 7% 1,11 0,08 1,19      |        |
    When the engine reads the receipt
    Then the total is "4.19"
    And the currency is "EUR"
    And the payment method is "cash"
    And the tax lines are:
      | label | rate | amount |
      | A     | 19   | 0.48   |
      | B     | 7    | 0.08   |

  Scenario Outline: Amounts in every number format
    Given a recognized page with these rows:
      | SHOP    |          |
      | ITEM    | <amount> |
      | <label> | <amount> |
    When the engine reads the receipt
    Then the total is "<total>"
    And the items are:
      | description | quantity | unit price | amount  |
      | ITEM        |          |            | <total> |

    Examples:
      | amount   | label       | total   |
      | 1.234,56 | TOTAL LEI   | 1234.56 |
      | 1,234.56 | TOTAL       | 1234.56 |
      | 1'234.50 | TOTAL CHF   | 1234.50 |
      | 1234,56  | SUMME       | 1234.56 |
      | 12,50    | TOTALE      | 12.50   |
      | 12.50    | MONTANT TTC | 12.50   |

  Scenario Outline: Dates in every format
    Given a recognized page with these rows:
      | SHOP               |      |
      | <label> <printed>  |      |
      | TOTAL              | 1,00 |
    When the engine reads the receipt
    Then the date is "<iso>"

    Examples:
      | label  | printed    | iso        |
      | DATA:  | 18.12.2026 | 2026-12-18 |
      | Datum  | 18.12.26   | 2026-12-18 |
      | Date   | 18/12/2026 | 2026-12-18 |
      | Fecha: | 18-12-2026 | 2026-12-18 |
      | Data   | 2026-12-18 | 2026-12-18 |

  Scenario Outline: Currencies by code, word or symbol
    Given a recognized page with these rows:
      | SHOP    |      |
      | <label> | 9,99 |
    When the engine reads the receipt
    Then the currency is "<currency>"

    Examples:
      | label     | currency |
      | TOTAL LEI | RON      |
      | TOTAL RON | RON      |
      | TOTAL €   | EUR      |
      | TOTAL EUR | EUR      |
      | TOTAL $   | USD      |
      | TOTAL £   | GBP      |
      | TOTAL CHF | CHF      |

  Scenario: An item amount that is not printed is computed from quantity and unit price
    Given a recognized page with these rows:
      | SHOP     |      |
      | CAFEA    |      |
      | 3 x 2,00 |      |
      | TOTAL    | 6,00 |
    When the engine reads the receipt
    Then the items are:
      | description | quantity | unit price | amount |
      | CAFEA       | 3        | 2.00       | 6.00   |
    And the confidence of the first item amount is below 0.9

  Scenario: Every value points to the words it was read from
    Given a recognized page with these rows:
      | SHOP  |      |
      | PAINE | 4,50 |
      | TOTAL | 4,50 |
    When the engine reads the receipt
    Then the total and every item amount have a source box on the page
