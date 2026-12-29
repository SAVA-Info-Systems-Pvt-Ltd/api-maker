
export type Json = string | number | boolean | null | { [key: string]: Json | undefined } | Json[]

export type Database = {
  
  "typed": {
          Tables: {
            "domains": {
                  Row: {
                    "a": string | null,"b": (string)[] | null,"c": unknown,"d": (unknown)[] | null,"e": (number)[] | null,"f": number,"g": Database["typed"]['Enums']["tone"] | null,"h": (Database["typed"]['Enums']["tone"])[] | null,"i": Database["typed"]['CompositeTypes']["pair"] | null,"id": number,"j": (Database["typed"]['CompositeTypes']["pair"])[] | null,"k": (number)[],"l": (number)[] | null,"m": (unknown)[] | null,"n": unknown,"o": unknown,"p": unknown,"q": unknown,"r": (string)[] | null
                  }
                  ComputedFields: never
                  Insert: {
                    "a"?: string | null,"b"?: (string)[] | null,"c": unknown,"d"?: (unknown)[] | null,"e"?: (number)[] | null,"f": number,"g"?: Database["typed"]['Enums']["tone"] | null,"h"?: (Database["typed"]['Enums']["tone"])[] | null,"i"?: Database["typed"]['CompositeTypes']["pair"] | null,"id"?: never,"j"?: (Database["typed"]['CompositeTypes']["pair"])[] | null,"k": (number)[],"l"?: (number)[] | null,"m"?: (unknown)[] | null,"n"?: unknown,"o"?: unknown,"p"?: unknown,"q"?: unknown,"r"?: (string)[] | null
                  }
                  Update: {
                    "a"?: string | null,"b"?: (string)[] | null,"c"?: unknown,"d"?: (unknown)[] | null,"e"?: (number)[] | null,"f"?: number,"g"?: Database["typed"]['Enums']["tone"] | null,"h"?: (Database["typed"]['Enums']["tone"])[] | null,"i"?: Database["typed"]['CompositeTypes']["pair"] | null,"id"?: never,"j"?: (Database["typed"]['CompositeTypes']["pair"])[] | null,"k"?: (number)[],"l"?: (number)[] | null,"m"?: (unknown)[] | null,"n"?: unknown,"o"?: unknown,"p"?: unknown,"q"?: unknown,"r"?: (string)[] | null
                  }
                  Relationships: [
                    
                  ]
                },"filled": {
                  Row: {
                    "a": string,"b": string,"c": string,"d": string,"e": number,"f": number | null,"g": string | null,"id": number
                  }
                  ComputedFields: never
                  Insert: {
                    "a"?: string,"b"?: string,"c": string,"d": string,"e"?: number,"f"?: never,"g"?: string | null,"id"?: number
                  }
                  Update: {
                    "a"?: string,"b"?: string,"c"?: string,"d"?: string,"e"?: number,"f"?: never,"g"?: string | null,"id"?: number
                  }
                  Relationships: [
                    
                  ]
                },"people": {
                  Row: {
                    "born": string,"id": number,"info": NonNullable<Json>,"name": string,"nick": string | null,"plain": Json | null,"team": number | null,"tone": Database["typed"]['Enums']["tone"],"until": string | null,"initials": string | null,"team_of": {
              "id": number,
"made": string | null,
"title": string,
"town": number | null
            } | null,"word_of": string | null
                  }
                  ComputedFields: "initials" | "team_of" | "word_of"
                  Insert: {
                    "born"?: string,"id": number,"info"?: NonNullable<Json>,"name": string,"nick"?: string | null,"plain"?: Json | null,"team"?: number | null,"tone"?: Database["typed"]['Enums']["tone"],"until"?: string | null
                  }
                  Update: {
                    "born"?: string,"id"?: number,"info"?: NonNullable<Json>,"name"?: string,"nick"?: string | null,"plain"?: Json | null,"team"?: number | null,"tone"?: Database["typed"]['Enums']["tone"],"until"?: string | null
                  }
                  Relationships: [
                    {
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_full"
      referencedColumns: ["t"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_left"
      referencedColumns: ["team"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_of_left_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_sub_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_teams"
      referencedColumns: ["id"]
    }
                  ]
                },"teams": {
                  Row: {
                    "id": number,"made": string | null,"title": string,"town": number | null,"people_of": {
              "born": string,
"id": number,
"info": NonNullable<Json>,
"name": string,
"nick": string | null,
"plain": Json | null,
"team": number | null,
"tone": Database["typed"]['Enums']["tone"],
"until": string | null
            } | null
                  }
                  ComputedFields: "people_of"
                  Insert: {
                    "id": number,"made"?: string | null,"title": string,"town"?: number | null
                  }
                  Update: {
                    "id"?: number,"made"?: string | null,"title"?: string,"town"?: number | null
                  }
                  Relationships: [
                    {
      foreignKeyName: "teams_town_fkey"
      columns: ["town"]
isOneToOne: false
      referencedRelation: "v_towns"
      referencedColumns: ["id"]
    }
                  ]
                }
          }
          Views: {
            "m_count": {
                  Row: {
                    "n": number,"team": number,"word": string
                  }
                  ComputedFields: never
                  Relationships: [
                    {
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_full"
      referencedColumns: ["t"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_left"
      referencedColumns: ["team"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_of_left_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_sub_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_teams"
      referencedColumns: ["id"]
    }
                  ]
                },"v_casts": {
                  Row: {
                    "a": number,"b": string,"c": string,"d": string,"e": string | null,"f": string | null,"g": string,"h": string,"i": number | null,"j": number | null,"k": boolean | null,"l": number,"m": string | null,"n": string,"o": number,"p": string,"q": string,"r": string,"s": number,"t": unknown,"u": string,"v": (number)[] | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_coalesce": {
                  Row: {
                    "a": string,"b": string,"c": string | null,"d": string,"e": string | null,"f": number | null,"g": string | null,"h": number
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_comments": {
                  Row: {
                    "nick": string,"plain": NonNullable<Json>,"team": number | null,"top": number | null,"until": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    {
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_full"
      referencedColumns: ["t"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_left"
      referencedColumns: ["team"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_of_left_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_sub_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_teams"
      referencedColumns: ["id"]
    }
                  ]
                },"v_constants": {
                  Row: {
                    "json": NonNullable<Json>,"list": (number)[] | null,"none": string | null,"one": number,"tone": Database["typed"]['Enums']["tone"],"word": string,"yes": boolean
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_count": {
                  Row: {
                    "d": number,"f": number,"m": number,"n": number,"s": number | null,"team": number | null,"x": string | null,"counted": number | null
                  }
                  ComputedFields: "counted"
                  Relationships: [
                    {
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_full"
      referencedColumns: ["t"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_left"
      referencedColumns: ["team"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_of_left_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_sub_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_teams"
      referencedColumns: ["id"]
    }
                  ]
                },"v_cross": {
                  Row: {
                    "name": string,"title": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_distinct": {
                  Row: {
                    "name": string,"nick": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_domains": {
                  Row: {
                    "a": string | null,"b": (string)[] | null,"c": unknown,"f": number,"g": number,"h": number
                  }
                  ComputedFields: never
                  Insert: {
                           "a"?: string | null,"b"?: (string)[] | null,"c"?: unknown,"f"?: number | null,"g"?: never,"h"?: never
                         }
                        Update: {
                           "a"?: string | null,"b"?: (string)[] | null,"c"?: unknown,"f"?: number | null,"g"?: never,"h"?: never
                         }
                        Relationships: [
                    
                  ]
                },"v_expressions": {
                  Row: {
                    "a": string | null,"b": string | null,"c": string | null,"d": string | null,"e": number | null,"f": string | null,"g": (string)[] | null,"h": string | null,"i": boolean | null,"j": string | null,"k": boolean | null,"l": boolean | null,"m": boolean | null,"n": boolean | null,"o": Json | null,"p": string | null,"r": boolean | null,"s": number | null,"t": number | null,"u": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_full": {
                  Row: {
                    "name": string | null,"p": number | null,"t": number | null,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_group": {
                  Row: {
                    "id": string,"n": number,"name": string,"small": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_having": {
                  Row: {
                    "name": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_inner": {
                  Row: {
                    "made": string | null,"name": string,"title": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_invoker": {
                  Row: {
                    "id": number,"name": string
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"name"?: string | null
                         }
                        Update: {
                           "id"?: number | null,"name"?: string | null
                         }
                        Relationships: [
                    
                  ]
                },"v_joined": {
                  Row: {
                    "id": number,"name": string,"title": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_lateral": {
                  Row: {
                    "n": number,"name": string | null,"title": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_left": {
                  Row: {
                    "id": number,"name": string,"shown": string,"team": number | null,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_natural": {
                  Row: {
                    "id": number,"name": string,"nick": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_nested": {
                  Row: {
                    "name": string,"other": string,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_nested_right": {
                  Row: {
                    "name": string,"other": string | null,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_of_left": {
                  Row: {
                    "name": string,"shown": string,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_of_left_left": {
                  Row: {
                    "id": number,"n": number | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_of_view": {
                  Row: {
                    "d": number,"f": number,"m": number,"n": number,"s": number | null,"team": number | null,"x": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    {
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_full"
      referencedColumns: ["t"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_left"
      referencedColumns: ["team"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_of_left_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_sub_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_teams"
      referencedColumns: ["id"]
    }
                  ]
                },"v_plain": {
                  Row: {
                    "id": number,"info": NonNullable<Json>,"name": string,"nick": string | null,"plain": Json | null,"tone": Database["typed"]['Enums']["tone"]
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"info"?: Json | null,"name"?: string | null,"nick"?: string | null,"plain"?: Json | null,"tone"?: Database["typed"]['Enums']["tone"] | null
                         }
                        Update: {
                           "id"?: number | null,"info"?: Json | null,"name"?: string | null,"nick"?: string | null,"plain"?: Json | null,"tone"?: Database["typed"]['Enums']["tone"] | null
                         }
                        Relationships: [
                    
                  ]
                },"v_recursive": {
                  Row: {
                    "n": number | null,"name": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_right": {
                  Row: {
                    "name": string | null,"title": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_rollup": {
                  Row: {
                    "n": number | null,"name": string | null,"team": number | null
                  }
                  ComputedFields: never
                  Relationships: [
                    {
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_full"
      referencedColumns: ["t"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_left"
      referencedColumns: ["team"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_of_left_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_sub_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["team"]
isOneToOne: false
      referencedRelation: "v_teams"
      referencedColumns: ["id"]
    }
                  ]
                },"v_series": {
                  Row: {
                    "g": number | null,"h": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_sub": {
                  Row: {
                    "loud": string | null,"n": number,"name": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_sub_left": {
                  Row: {
                    "id": number,"n": number | null,"name": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_sub_union": {
                  Row: {
                    "id": number | null,"name": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_system": {
                  Row: {
                    "id": number,"tableoid": unknown
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"tableoid"?: never
                         }
                        Update: {
                           "id"?: number | null,"tableoid"?: never
                         }
                        Relationships: [
                    
                  ]
                },"v_team_of_people": {
                  Row: {
                    "id": number,"of_team": number | null
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"of_team"?: number | null
                         }
                        Update: {
                           "id"?: number | null,"of_team"?: number | null
                         }
                        Relationships: [
                    {
      foreignKeyName: "people_team_fkey"
      columns: ["of_team"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["of_team"]
isOneToOne: false
      referencedRelation: "v_full"
      referencedColumns: ["t"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["of_team"]
isOneToOne: false
      referencedRelation: "v_left"
      referencedColumns: ["team"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["of_team"]
isOneToOne: false
      referencedRelation: "v_of_left_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["of_team"]
isOneToOne: false
      referencedRelation: "v_sub_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "people_team_fkey"
      columns: ["of_team"]
isOneToOne: false
      referencedRelation: "v_teams"
      referencedColumns: ["id"]
    }
                  ]
                },"v_teams": {
                  Row: {
                    "id": number,"title": string,"town": number | null
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"title"?: string | null,"town"?: number | null
                         }
                        Update: {
                           "id"?: number | null,"title"?: string | null,"town"?: number | null
                         }
                        Relationships: [
                    {
      foreignKeyName: "teams_town_fkey"
      columns: ["town"]
isOneToOne: false
      referencedRelation: "v_towns"
      referencedColumns: ["id"]
    }
                  ]
                },"v_towns": {
                  Row: {
                    "country": string,"id": number,"name": string | null
                  }
                  ComputedFields: never
                  Insert: {
                           "country"?: string | null,"id"?: number | null,"name"?: string | null
                         }
                        Update: {
                           "country"?: string | null,"id"?: number | null,"name"?: string | null
                         }
                        Relationships: [
                    
                  ]
                },"v_trigger": {
                  Row: {
                    "id": number | null,"name": string | null
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"name"?: string | null
                         }
                        Relationships: [
                    
                  ]
                },"v_union": {
                  Row: {
                    "id": number | null,"name": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_using": {
                  Row: {
                    "id": number,"name": string,"other": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_using_full": {
                  Row: {
                    "id": number | null,"name": string | null,"other": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_using_left": {
                  Row: {
                    "id": number,"name": string,"other": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_values": {
                  Row: {
                    "a": number | null,"b": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_window": {
                  Row: {
                    "at": number | null,"before": string | null,"id": number,"same": number,"whole": number
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_with": {
                  Row: {
                    "id": number,"n": number,"name": string,"nick": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_with_deeper": {
                  Row: {
                    "id": number,"name": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_with_levels": {
                  Row: {
                    "name": string,"one": number | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                }
          }
          Functions: {
            "a_record":
{ Args: Record<PropertyKey, never>; Returns: Record<string, unknown>
                           },
"counted":
{ Args: { "v": Omit<Database["typed"]['Views']["v_count"]['Row'], Database["typed"]['Views']["v_count"]['ComputedFields']> }; Returns: number
                           },
"f_all_said":
{ Args: Record<PropertyKey, never>; Returns: {
              "a": number,"b": number
            }[]
                           },
"f_atomic":
{ Args: Record<PropertyKey, never>; Returns: {
              "id": number,"n": number,"name": string,"nick": string
            }[]
                           },
"f_domain":
{ Args: { "a": string,"b": (string)[],"c"?: number }; Returns: string
                           },
"f_list":
{ Args: { "l": (number)[] }; Returns: (number)[]
                           },
"f_pair":
{ Args: { "p": Database["typed"]['CompositeTypes']["pair"] }; Returns: Database["typed"]['CompositeTypes']["pair"]
                           },
"f_pairs":
{ Args: Record<PropertyKey, never>; Returns: Database["typed"]['CompositeTypes']["pair"][]
                          SetofOptions: {
        from: "*"
        to: "pair"
        isOneToOne: false
        isSetofReturn: true
      } },
"f_said":
{ Args: Record<PropertyKey, never>; Returns: {
              "a": number,"b": number
            }[]
                           },
"f_table":
{ Args: { "want": number }; Returns: {
              "id": number,"name": string,"tone": Database["typed"]['Enums']["tone"],"words": (string)[]
            }[]
                           },
"f_tones":
{ Args: Record<PropertyKey, never>; Returns: Database["typed"]['Enums']["tone"][]
                           },
"initials":
{ Args: { "p": Omit<Database["typed"]['Tables']["people"]['Row'], Database["typed"]['Tables']["people"]['ComputedFields']> }; Returns: string
                           },
"json_in":
{ Args: { "": Json }; Returns: Json
                           },
"many":
{ Args: { "a": (number)[] }; Returns: (number)[]
                           },
"nothing":
{ Args: Record<PropertyKey, never>; Returns: undefined
                           },
"Odd name":
{ Args: { "a b": number }; Returns: number
                           },
"outs":
{ Args: { "a": number,"d": number }; Returns: Record<string, unknown>
                           },
"people_of":
{ Args: { "t": Omit<Database["typed"]['Tables']["teams"]['Row'], Database["typed"]['Tables']["teams"]['ComputedFields']> }; Returns: {
              "born": string,
"id": number,
"info": NonNullable<Json>,
"name": string,
"nick": string | null,
"plain": Json | null,
"team": number | null,
"tone": Database["typed"]['Enums']["tone"],
"until": string | null
            }[]
                          SetofOptions: {
        from: "typed.teams"
        to: "people"
        isOneToOne: false
        isSetofReturn: true
      } },
"team_of":
{ Args: { "p": Omit<Database["typed"]['Tables']["people"]['Row'], Database["typed"]['Tables']["people"]['ComputedFields']> }; Returns: {
              "id": number,
"made": string | null,
"title": string,
"town": number | null
            }
                          SetofOptions: {
        from: "typed.people"
        to: "teams"
        isOneToOne: true
        isSetofReturn: true
      } },
"towns_all":
{ Args: Record<PropertyKey, never>; Returns: Database["typed_else"]['Tables']["towns"]['Row'][]
                          SetofOptions: {
        from: "*"
        to: "towns"
        isOneToOne: false
        isSetofReturn: true
      } },
"twice":
{ Args: { "a": number }; Returns: { error: true } & "Could not choose the best candidate function between: typed.twice(a => int4), typed.twice(a => text). Try renaming the parameters or the function itself in the database so function overloading can be resolved"
                           } |
{ Args: { "a": number,"b": number }; Returns: number
                           } |
{ Args: { "a": string }; Returns: { error: true } & "Could not choose the best candidate function between: typed.twice(a => int4), typed.twice(a => text). Try renaming the parameters or the function itself in the database so function overloading can be resolved"
                           },
"word_of":
{ Args: { "": Database["typed"]['Tables']["people"]['Row'] }; Returns: { error: true } & "the function typed.word_of with parameter or with a single unnamed json/jsonb parameter, but no matches were found in the schema cache"
                           }
          }
          Enums: {
            "tone": "low"|"high"
          }
          CompositeTypes: {
            "pair": {
                        "a": string | null,"b": (string)[] | null,"c": number | null,"d": Database["typed"]['Enums']["tone"] | null,"e": (Database["typed"]['Enums']["tone"])[] | null,"f": string | null
                      }
          }
        },"typed_else": {
          Tables: {
            "countries": {
                  Row: {
                    "code": string,"name": string
                  }
                  ComputedFields: never
                  Insert: {
                    "code": string,"name": string
                  }
                  Update: {
                    "code"?: string,"name"?: string
                  }
                  Relationships: [
                    
                  ]
                },"towns": {
                  Row: {
                    "country": string,"id": number,"name": string | null
                  }
                  ComputedFields: never
                  Insert: {
                    "country": string,"id": number,"name"?: string | null
                  }
                  Update: {
                    "country"?: string,"id"?: number,"name"?: string | null
                  }
                  Relationships: [
                    {
      foreignKeyName: "towns_country_fkey"
      columns: ["country"]
isOneToOne: false
      referencedRelation: "countries"
      referencedColumns: ["code"]
    }
                  ]
                }
          }
          Views: {
            "v_people": {
                  Row: {
                    "id": number,"name": string,"team": number | null
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"name"?: string | null,"team"?: number | null
                         }
                        Update: {
                           "id"?: number | null,"name"?: string | null,"team"?: number | null
                         }
                        Relationships: [
                    
                  ]
                }
          }
          Functions: {
            [_ in never]: never
          }
          Enums: {
            [_ in never]: never
          }
          CompositeTypes: {
            [_ in never]: never
          }
        }
}

type DatabaseWithoutInternals = Omit<Database, '__InternalSupabase'>

type DefaultSchema = DatabaseWithoutInternals[Extract<keyof Database, "typed">]

export type Tables<
  DefaultSchemaTableNameOrOptions extends
    | keyof (DefaultSchema["Tables"] & DefaultSchema["Views"])
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
        DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
      DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])[TableName] extends {
      Row: infer R
    }
    ? R
    : never
  : DefaultSchemaTableNameOrOptions extends keyof (DefaultSchema["Tables"] & DefaultSchema["Views"])
  ? (DefaultSchema["Tables"] & DefaultSchema["Views"])[DefaultSchemaTableNameOrOptions] extends {
      Row: infer R
    }
    ? R
    : never
  : never

export type TablesInsert<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Insert: infer I
    }
    ? I
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
  ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
      Insert: infer I
    }
    ? I
    : never
  : never

export type TablesUpdate<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Update: infer U
    }
    ? U
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
  ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
      Update: infer U
    }
    ? U
    : never
  : never

export type Enums<
  DefaultSchemaEnumNameOrOptions extends
    | keyof DefaultSchema["Enums"]
    | { schema: keyof DatabaseWithoutInternals },
  EnumName extends DefaultSchemaEnumNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"]
    : never = never
> = DefaultSchemaEnumNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"][EnumName]
  : DefaultSchemaEnumNameOrOptions extends keyof DefaultSchema["Enums"]
  ? DefaultSchema["Enums"][DefaultSchemaEnumNameOrOptions]
  : never

export type CompositeTypes<
  PublicCompositeTypeNameOrOptions extends
    | keyof DefaultSchema["CompositeTypes"]
    | { schema: keyof DatabaseWithoutInternals },
  CompositeTypeName extends PublicCompositeTypeNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"]
    : never = never
> = PublicCompositeTypeNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"][CompositeTypeName]
  : PublicCompositeTypeNameOrOptions extends keyof DefaultSchema["CompositeTypes"]
  ? DefaultSchema["CompositeTypes"][PublicCompositeTypeNameOrOptions]
  : never

export const Constants = {
  "typed": {
          Enums: {
            "tone": ["low", "high"]
          }
        },"typed_else": {
          Enums: {
            
          }
        }
} as const
