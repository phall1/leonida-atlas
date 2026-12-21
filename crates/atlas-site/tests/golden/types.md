---
agent:
  instructions: "Use this search API to find relevant GTA VI records and places across this site with keywords, instead of crawling individual pages. Results are returned in Markdown."
  endpoint: "https://gta.phall.io/.well-known/search?q={query}"
  method: "GET"
  documentation: "https://gta.phall.io/llms.txt"
---

# Data types and coverage

> Every entity type in the knowledge layer, the facts it can carry, and how many records actually know each fact. Unknown means no source records it.

Canonical: https://gta.phall.io/types

## Verification statuses

| Status | Meaning |
| --- | --- |
| `confirmed` | Read from the game files, or marked confirmed by the publishing source after checking the game. |
| `community-reported` | Mapped or written by a community source and not independently checked. |
| `estimated` | Computed or positioned approximately. |
| `speculative` | The source itself says it is unconfirmed. |
| `unknown` | No source this atlas uses records it. The value is null. This is not a negative answer. |

## Vehicles (441)

Every vehicle model in the game files, with its class, the GTAVIMap spawn groups it appears in, published ratings and how to get it. [Browse](/vehicles) · [JSON](/api/entities?type=vehicle)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `make` | 241 | 200 |
| `displayName` | 294 | 147 |
| `displayMake` | 289 | 152 |
| `vehicleClass` | 440 | 1 |
| `mapGroups` | 395 | 46 |
| `type` | 440 | 1 |
| `year` | 327 | 114 |
| `swankness` | 327 | 114 |
| `spawnCount` | 440 | 1 |
| `storyDependent` | 395 | 46 |
| `topSpeed` (km/h) | 0 | 441 |
| `speedRating` (/10) | 139 | 302 |
| `accelerationRating` (/10) | 139 | 302 |
| `brakingRating` (/10) | 0 | 441 |
| `tractionRating` (/10) | 65 | 376 |
| `asphaltHandlingRating` (/10) | 90 | 351 |
| `offRoadHandlingRating` (/10) | 139 | 302 |
| `strengthRating` (/10) | 139 | 302 |
| `seats` | 216 | 225 |
| `cargoCapacity` | 68 | 373 |
| `storable` | 0 | 441 |
| `registrable` | 93 | 348 |
| `theftSecurity` | 28 | 413 |
| `tracker` | 72 | 369 |
| `price` ($) | 0 | 441 |
| `listedStoryPrice` ($) | 53 | 388 |
| `registerCost` ($) | 56 | 385 |
| `registrationRequirement` | 1 | 440 |
| `sellValue` ($) | 100 | 341 |
| `howToObtain` | 397 | 44 |
| `missionUse` | 4 | 437 |
| `availableFromChapter` | 3 | 438 |

## Weapons (174)

Weapons by manufacturer and class, with how to get them and published prices. [Browse](/weapons) · [JSON](/api/entities?type=weapon)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `manufacturer` | 155 | 19 |
| `weaponClass` | 174 | 0 |
| `slot` | 155 | 19 |
| `unique` | 174 | 0 |
| `price` ($) | 59 | 115 |
| `howToObtain` | 128 | 46 |
| `damage` | 0 | 174 |
| `damageRating` (/10) | 129 | 45 |
| `accuracyRating` (/10) | 129 | 45 |
| `rangeRating` (/10) | 129 | 45 |
| `handlingRating` (/10) | 129 | 45 |
| `overallRating` (/10) | 129 | 45 |
| `magazineSize` (rounds) | 128 | 46 |
| `availableFromChapter` | 0 | 174 |

## Wildlife (243)

Animal species with their recorded spawn habitats. [Browse](/wildlife) · [JSON](/api/entities?type=species)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `group` | 243 | 0 |
| `habitats` | 243 | 0 |

## Characters (48)

The cast: protagonists, supporting characters and contacts, with affiliations and the places and vehicles linked to them. [Browse](/characters) · [JSON](/api/entities?type=character)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `role` | 48 | 0 |
| `affiliations` | 26 | 22 |
| `homeRegion` | 33 | 15 |
| `voiceActor` | 18 | 30 |
| `availableFromChapter` | 0 | 48 |

## Robbery targets (763)

Places that can be robbed: banks, jewellers, stores, compounds and safes, with GTAVIMap's security level, take value and valuables where it records them. [Browse](/robberies) · [JSON](/api/entities?type=robbery)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `targetKind` | 763 | 0 |
| `securityLevel` | 132 | 631 |
| `payoutMin` ($) | 104 | 659 |
| `payoutMax` ($) | 104 | 659 |
| `cashRegisters` | 135 | 628 |
| `cashDrawers` | 27 | 736 |
| `safes` | 121 | 642 |
| `vaults` | 8 | 755 |
| `depositBoxes` | 15 | 748 |
| `valuables` | 42 | 721 |
| `code` | 37 | 726 |
| `requiredEquipment` | 0 | 763 |
| `lootEquipment` | 27 | 736 |
| `prerequisites` | 62 | 701 |
| `crewSize` | 0 | 763 |
| `countsForCompletion` | 18 | 745 |
| `availableFromChapter` | 62 | 701 |

## Properties (30)

Garages and safehouses, with price, vehicle capacity and income where published. [Browse](/properties) · [JSON](/api/entities?type=property)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `propertyType` | 30 | 0 |
| `price` ($) | 8 | 22 |
| `basePrice` ($) | 7 | 23 |
| `vehicleCapacity` | 19 | 11 |
| `income` | 0 | 30 |
| `features` | 19 | 11 |
| `unlockRequirement` | 23 | 7 |
| `availableFromChapter` | 19 | 11 |

## Criminal operations (15)

Gangs, illegal operations and businesses that buy stolen goods. [Browse](/businesses) · [JSON](/api/entities?type=business)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `sites` | 12 | 3 |
| `kind` | 15 | 0 |
| `acceptedGoods` | 3 | 12 |
| `prerequisites` | 2 | 13 |
| `availableFromChapter` | 3 | 12 |

## Collectible sets (62)

Sets to complete (cards, flamingos, doubloons...) with totals, mapped locations and rewards. [Browse](/collectibles) · [JSON](/api/entities?type=collectible)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `total` | 29 | 33 |
| `mapped` | 62 | 0 |
| `access` | 25 | 37 |
| `reward` | 25 | 37 |
| `availableFromChapter` | 0 | 62 |

## Story chapters (5)

The story's chapters, their missions in order, and what sources say becomes available in each. [Browse](/chapters) · [JSON](/api/entities?type=chapter)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `number` | 5 | 0 |
| `title` | 5 | 0 |
| `missionCount` | 5 | 0 |

## Missions (95)

Story missions with chapter and published order. Prerequisites, rewards and equipment are listed where a source has them. [Browse](/missions) · [JSON](/api/entities?type=mission)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `chapter` | 95 | 0 |
| `order` | 88 | 7 |
| `giver` | 91 | 4 |
| `prerequisites` | 29 | 66 |
| `rewards` | 60 | 35 |
| `cashReward` ($) | 25 | 70 |
| `crew` | 1 | 94 |
| `requiredEquipment` | 3 | 92 |
| `recommendedLoadout` | 0 | 95 |
| `objectives` | 5 | 90 |

## Equipment (4)

Heist and mission gear other than weapons. [Browse](/equipment) · [JSON](/api/entities?type=equipment)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `price` ($) | 0 | 4 |
| `howToObtain` | 4 | 0 |
| `availableFromChapter` | 4 | 0 |

## Mechanics (0)

Game systems such as wanted levels, heat or laundering. [Browse](/mechanics) · [JSON](/api/entities?type=mechanic) · **Gap:** No machine-readable source with reuse permission documents GTA VI's mechanics yet.

## Rewards (40)

Named valuables found in robbery targets (unique vehicles, custom weapons, safes), linked to where they are. [Browse](/rewards) · [JSON](/api/entities?type=reward)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `kind` | 40 | 0 |
| `foundIn` | 40 | 0 |

## Regions (96)

Counties, cities, districts and neighbourhoods of Leonida. [Browse](/regions) · [JSON](/api/entities?type=region)

| Fact key | Known | Unknown |
| --- | --- | --- |
| `kind` | 96 | 0 |
