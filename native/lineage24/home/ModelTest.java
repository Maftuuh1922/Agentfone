package dev.agentfone.home;
import java.util.*;
public class ModelTest {
 public static void main(String[] args) {
  Model m = new Model(Arrays.asList("self","f","a","b","a","d","c","e"),"self",p->p);
  assert m.dock.equals(Arrays.asList("a","b","c","d")) : m.dock;
  assert m.grid.equals(Arrays.asList("e","f")) : m.grid;
  System.out.println("PASS unique sorted first four, self excluded, disjoint overflow");
  Model small = new Model(Arrays.asList("z","a","x"),"self",p->p.equals("x")?"Beta":"Alpha");
  assert small.grid.isEmpty() && small.dock.equals(Arrays.asList("a","z","x"));
  assert m.search(" ").size()==6 && m.search("E").equals(Collections.singletonList("e"));
  assert small.search(" PHa ").equals(Arrays.asList("a","z"));
  assert small.search("z").isEmpty();
  assert new Model(Collections.emptyList(),"self",p->p).search("").isEmpty();
  System.out.println("PASS short dock, tie break, drawer includes dock, trimmed label-only search, empty");
 }
}
