
export type Json = string | number | boolean | null | { [key: string]: Json | undefined } | Json[]

export type Database = {
  
  "shapes": {
          Tables: {
            "_x": {
                  Row: {
                    "id": number | null
                  }
                  ComputedFields: never
                  Insert: {
                    "id"?: number | null
                  }
                  Update: {
                    "id"?: number | null
                  }
                  Relationships: [
                    
                  ]
                },"a": {
                  Row: {
                    "id": number,"name": string,"note": string | null
                  }
                  ComputedFields: never
                  Insert: {
                    "id": number,"name": string,"note"?: string | null
                  }
                  Update: {
                    "id"?: number,"name"?: string,"note"?: string | null
                  }
                  Relationships: [
                    
                  ]
                },"b": {
                  Row: {
                    "a_id": number,"id": number,"more": string | null,"title": string
                  }
                  ComputedFields: never
                  Insert: {
                    "a_id": number,"id": number,"more"?: string | null,"title": string
                  }
                  Update: {
                    "a_id"?: number,"id"?: number,"more"?: string | null,"title"?: string
                  }
                  Relationships: [
                    {
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "a"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "m_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "Odd (one"
      referencedColumns: ["a(b"]
    },{
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "v_full"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "v_group"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "v_hidden_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "v_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "v_of_view"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "v_of_view_left"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "v_right"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "b_a_id_fkey"
      columns: ["a_id"]
isOneToOne: false
      referencedRelation: "v_using"
      referencedColumns: ["id"]
    }
                  ]
                },"c": {
                  Row: {
                    "b_id": number | null,"id": number,"label": string
                  }
                  ComputedFields: never
                  Insert: {
                    "b_id"?: number | null,"id": number,"label": string
                  }
                  Update: {
                    "b_id"?: number | null,"id"?: number,"label"?: string
                  }
                  Relationships: [
                    {
      foreignKeyName: "c_b_id_fkey"
      columns: ["b_id"]
isOneToOne: false
      referencedRelation: "b"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "c_b_id_fkey"
      columns: ["b_id"]
isOneToOne: false
      referencedRelation: "v_full"
      referencedColumns: ["b_id"]
    },{
      foreignKeyName: "c_b_id_fkey"
      columns: ["b_id"]
isOneToOne: false
      referencedRelation: "v_inner"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "c_b_id_fkey"
      columns: ["b_id"]
isOneToOne: false
      referencedRelation: "v_left"
      referencedColumns: ["b_id"]
    },{
      foreignKeyName: "c_b_id_fkey"
      columns: ["b_id"]
isOneToOne: false
      referencedRelation: "v_of_view"
      referencedColumns: ["b_id"]
    },{
      foreignKeyName: "c_b_id_fkey"
      columns: ["b_id"]
isOneToOne: false
      referencedRelation: "v_of_view_left"
      referencedColumns: ["vid"]
    },{
      foreignKeyName: "c_b_id_fkey"
      columns: ["b_id"]
isOneToOne: false
      referencedRelation: "v_right"
      referencedColumns: ["b_id"]
    }
                  ]
                },"d": {
                  Row: {
                    "id": number,"j": NonNullable<Json>,"w": string
                  }
                  ComputedFields: never
                  Insert: {
                    "id": number,"j": NonNullable<Json>,"w": string
                  }
                  Update: {
                    "id"?: number,"j"?: NonNullable<Json>,"w"?: string
                  }
                  Relationships: [
                    
                  ]
                },"e": {
                  Row: {
                    "_a": number | null,"A": number | null,"a_b": number | null,"a1": number | null,"a10": number | null,"a2": number | null,"ab": number | null,"b": number | null,"z": number | null,"Z": number | null
                  }
                  ComputedFields: never
                  Insert: {
                    "_a"?: number | null,"A"?: number | null,"a_b"?: number | null,"a1"?: number | null,"a10"?: number | null,"a2"?: number | null,"ab"?: number | null,"b"?: number | null,"z"?: number | null,"Z"?: number | null
                  }
                  Update: {
                    "_a"?: number | null,"A"?: number | null,"a_b"?: number | null,"a1"?: number | null,"a10"?: number | null,"a2"?: number | null,"ab"?: number | null,"b"?: number | null,"z"?: number | null,"Z"?: number | null
                  }
                  Relationships: [
                    
                  ]
                },"y": {
                  Row: {
                    "id": number | null
                  }
                  ComputedFields: never
                  Insert: {
                    "id"?: number | null
                  }
                  Update: {
                    "id"?: number | null
                  }
                  Relationships: [
                    
                  ]
                },"Zed": {
                  Row: {
                    "id": number | null
                  }
                  ComputedFields: never
                  Insert: {
                    "id"?: number | null
                  }
                  Update: {
                    "id"?: number | null
                  }
                  Relationships: [
                    
                  ]
                }
          }
          Views: {
            "m_left": {
                  Row: {
                    "id": number,"name": string,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"Odd (one": {
                  Row: {
                    "a(b": number,"c d": string
                  }
                  ComputedFields: never
                  Insert: {
                           "a(b"?: number | null,"c d"?: string | null
                         }
                        Update: {
                           "a(b"?: number | null,"c d"?: string | null
                         }
                        Relationships: [
                    
                  ]
                },"v_cte": {
                  Row: {
                    "name": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_domain": {
                  Row: {
                    "id": number,"j": NonNullable<Json>,"w": string
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"j"?: Json | null,"w"?: string | null
                         }
                        Update: {
                           "id"?: number | null,"j"?: Json | null,"w"?: string | null
                         }
                        Relationships: [
                    
                  ]
                },"v_expr": {
                  Row: {
                    "one": number | null,"x": string | null,"y": string | null,"z": string
                  }
                  ComputedFields: never
                  Insert: {
                           "one"?: never,"x"?: never,"y"?: never,"z"?: string | null
                         }
                        Update: {
                           "one"?: never,"x"?: never,"y"?: never,"z"?: string | null
                         }
                        Relationships: [
                    
                  ]
                },"v_full": {
                  Row: {
                    "b_id": number | null,"id": number | null,"name": string | null,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_group": {
                  Row: {
                    "id": number,"n": number | null,"name": string,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_hidden": {
                  Row: {
                    "id": number,"name": string,"note": string | null
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"name"?: string | null,"note"?: string | null
                         }
                        Update: {
                           "id"?: number | null,"name"?: string | null,"note"?: string | null
                         }
                        Relationships: [
                    
                  ]
                },"v_hidden_left": {
                  Row: {
                    "id": number,"name": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_inner": {
                  Row: {
                    "id": number,"name": string,"note": string | null,"title": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_lateral": {
                  Row: {
                    "name": string,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_left": {
                  Row: {
                    "b_id": number | null,"id": number,"name": string,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_left_inner": {
                  Row: {
                    "label": string,"name": string,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_nested": {
                  Row: {
                    "label": string | null,"name": string,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_of_view": {
                  Row: {
                    "b_id": number | null,"id": number,"name": string,"title": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_of_view_left": {
                  Row: {
                    "id": number,"vid": number | null,"vname": string | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_right": {
                  Row: {
                    "b_id": number,"id": number | null,"name": string | null,"title": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_sub": {
                  Row: {
                    "name": string,"title": string | null
                  }
                  ComputedFields: never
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
                    "id": number,"label": string | null,"name": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                }
          }
          Functions: {
            "_g":
{ Args: Record<PropertyKey, never>; Returns: number
                           },
"f":
{ Args: { "alpha"?: number,"mid"?: string,"zeta": string }; Returns: {
              "abe": string,"zed": number
            }[]
                           },
"f2":
{ Args: { "_a": number,"A": number,"b": Omit<Database["shapes"]['Tables']["a"]['Row'], Database["shapes"]['Tables']["a"]['ComputedFields']> }; Returns: string
                           },
"over":
{ Args: { "a": number,"b": number }; Returns: number
                           } |
{ Args: { "a": string,"c": number,"z": number }; Returns: number
                           },
"rt":
{ Args: Record<PropertyKey, never>; Returns: {
              "_a": number,"a": number,"B": number
            }[]
                           },
"Zf":
{ Args: Record<PropertyKey, never>; Returns: number
                           }
          }
          Enums: {
            "_c": "y","Color": "b"|"A","color2": "x"
          }
          CompositeTypes: {
            [_ in never]: never
          }
        }
}

type DatabaseWithoutInternals = Omit<Database, '__InternalSupabase'>

type DefaultSchema = DatabaseWithoutInternals[Extract<keyof Database, "shapes">]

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
  "shapes": {
          Enums: {
            "_c": ["y"],"Color": ["b", "A"],"color2": ["x"]
          }
        }
} as const
