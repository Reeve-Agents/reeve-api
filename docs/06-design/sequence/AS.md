# Sequences: Assets (AS)

One diagram per feature in [features/AS.md](../features/AS.md). Conventions and participants: [README.md](README.md). Each diagram names the decision message it raises (P2 format).

| ID | Serves | What it shows | Decision message |
|---|---|---|---|
| SEQ-AS-01 | F-AS-01 | An owner photo becomes a post image, checked, approved, posted | Use this picture for tomorrow's post? |
| SEQ-AS-02 | F-AS-02 | A short video is assembled from owner clips, checked, approved | Post this 15 second video? |
| SEQ-AS-03 | F-AS-03 | A 3D model is checked, shown privately, then shown on the listing | Show a turnable 3D view on the listing? |
| SEQ-AS-04 | F-AS-04 | A website draft is checked, previewed, approved and published | Put the new website online? |
| SEQ-AS-05 | F-AS-05 | The brand kit is set, approved and read by the other asset features | Use these colours and this logo on all posts? |

## SEQ-AS-01 Images

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Validator as Crew member (Validator)
    participant Connector
    participant Ledger
    Owner->>App: upload a photo of Kamar 4
    App->>API: store original, check type, size and content
    alt file refused
        API-->>App: refused with a plain reason
        API->>Ledger: receipt "photo refused"
    else file accepted
        API->>API: crop, resize, add text and logo from the brand kit
        API->>Validator: check the words and the price on the image
        alt claim or price differs from the record
            Validator-->>API: held, not shown for approval
            API->>Ledger: receipt "image held"
        else passes
            API->>Owner: DM "Use this picture for tomorrow's post?" recommend: use it
            alt owner approves
                Owner-->>API: use it
                API->>Connector: post with idempotency key, after the undo window
                API->>Ledger: receipt "image posted"
            else no answer
                API->>Ledger: receipt "not posted, no answer"
            end
        end
    end
```

## SEQ-AS-02 Short videos

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Validator as Crew member (Validator)
    participant Model as External service (generator)
    participant Connector
    participant Ledger
    Owner->>App: upload clips and ask for a short video
    App->>API: store originals, check type, length and size
    API->>API: assemble clips with script and captions from the plan
    opt owner wants a generated clip
        API->>Owner: DM "A generated clip costs Rp12.000. Allow it?" recommend: no
        alt owner allows and the cap has room
            Owner-->>API: allow
            API->>Model: request the clip
            Model-->>API: clip, data only, labelled made with AI
        else refused or over the cap
            API->>Ledger: receipt "generated clip refused"
        end
    end
    API->>Validator: check the script and captions
    alt passes
        API->>Owner: DM "Post this 15 second video?" recommend: keep as draft first
        alt owner posts it
            Owner-->>API: post it
            API->>Connector: post with idempotency key, after the undo window
            API->>Ledger: receipt "video posted"
        else no answer
            API->>Ledger: receipt "kept as draft"
        end
    else fails
        Validator-->>API: held, not shown for approval
        API->>Ledger: receipt "video held"
    end
```

## SEQ-AS-03 3D models

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Ledger
    Owner->>App: upload a glTF model for Kamar 4
    App->>API: store original, check size, parts and links
    alt file refused or links to other files
        API-->>App: refused, plain reason
        API->>Ledger: receipt "model refused"
    else accepted
        API->>App: open privately for the owner
        alt device too weak
            App-->>Owner: show a still picture instead
        else opens and turns
            App-->>Owner: turn and zoom
            API->>Owner: DM "Show a turnable 3D view on the listing?" recommend: keep it private first
            alt owner shows it
                Owner-->>API: show it
                API->>Ledger: receipt "3D view shown, labelled illustration"
            else no answer
                API->>Ledger: receipt "kept private"
            end
        end
    end
    Owner->>App: export as glTF
    App->>API: export request
    API-->>Owner: file with the same checks applied
```

## SEQ-AS-04 Website

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Validator as Crew member (Validator)
    participant Connector as Connector (hosting)
    participant X as External service (host)
    participant Ledger
    Owner->>App: ask for a website
    API->>API: draft pages from the records and the brand kit
    API->>Validator: check every claim and price against the records
    alt a claim differs or a fact is missing
        Validator-->>API: held, preview shows the gap
        API->>Ledger: receipt "site draft held"
    else passes
        API->>Owner: DM "Put the new website online?" recommend: keep as preview
        alt owner publishes
            Owner->>App: publish with passkey
            App->>API: signed approval for this exact version
            alt host is free or Hans has approved the cost
                API->>Connector: publish this version once
                Connector->>X: upload pages
                API->>Ledger: receipt "site published"
            else cost over the cap
                API->>Ledger: receipt "refused, cost over the cap"
            end
        else no answer
            API->>Ledger: receipt "kept as preview"
        end
    end
    Owner->>App: take the site offline
    API->>Connector: remove, keep the previous version
    API->>Ledger: receipt "site taken offline"
```

## SEQ-AS-05 Brand kit

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Validator as Crew member (Validator)
    participant Orch as Orchestrator
    participant Ledger
    Owner->>App: upload logo and pick colours and tone
    App->>API: store original logo, check type and size
    API->>Validator: check the tone words and the colour contrast
    alt logo unsafe or too large
        API-->>App: refused with a plain reason
    else passes
        API->>Owner: DM "Use these colours and this logo on all posts?" recommend: use them
        alt owner approves
            Owner-->>API: use them
            API->>Ledger: receipt "brand kit version 2 approved"
            Orch->>API: read the current kit for the next asset
        else no answer
            API->>Ledger: receipt "kit unchanged"
        end
    end
    Owner->>App: go back to the previous kit
    API->>Ledger: receipt "brand kit version 1 restored"
```
