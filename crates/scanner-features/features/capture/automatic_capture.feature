Feature: Automatic capture
  The camera takes the photo by itself when a large, sharp document is held
  still. The thresholds are the defaults from the specification.

  Background:
    Given a sharp document that fills 60% of the frame with 95% confidence

  Rule: A steady, suitable document is captured after the stability time

    Scenario: The document is held still long enough
      When the document stays still for 500 ms
      Then the scanner captures the page

    Scenario: The document is not held still long enough
      When the document stays still for 400 ms
      Then the scanner asks the user to hold steady

    Scenario: Movement restarts the stability time
      When the document stays still for 300 ms
      And the document moves by 10% of the frame
      And the document stays still for 300 ms
      Then the scanner asks the user to hold steady

  Rule: An unsuitable document is never captured

    Scenario Outline: The document is too small or the detection is unsure
      Given a sharp document that fills <area>% of the frame with <confidence>% confidence
      When the document stays still for 1000 ms
      Then the scanner keeps searching

      Examples:
        | area | confidence |
        | 20   | 95         |
        | 60   | 70         |

    Scenario Outline: A frame quality problem blocks capture
      Given the frame is <problem>
      When the document stays still for 1000 ms
      Then capture is blocked because the frame is <problem>

      Examples:
        | problem    |
        | blurry     |
        | glared     |
        | too dark   |
        | too bright |

  Rule: The scanner waits after each capture

    Scenario: No second capture during the cooldown
      When the document stays still for 500 ms
      And the document stays still for 500 ms
      Then the scanner waits before the next capture

    Scenario: A new capture after the cooldown
      When the document stays still for 500 ms
      And the document stays still for 1600 ms
      Then the scanner captures the page
