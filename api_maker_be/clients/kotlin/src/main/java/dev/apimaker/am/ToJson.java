package dev.apimaker.am;

/**
 * What says itself what it is as JSON : the answer of an API, the logs and the calls of g.sys write what
 * {@link #toJson()} gives in its place. A class of the code can be one too.
 */
public interface ToJson {
    /** The value of JSON this is : a map, a list, a text, a number, true, false or null. */
    Object toJson();
}
