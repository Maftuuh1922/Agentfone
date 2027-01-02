package dev.agentfone.home;
import java.util.*;
import java.util.function.Function;
final class Model {
 final List<String> dock = new ArrayList<>(), grid = new ArrayList<>();
 static final int COLUMNS = 4;
 private final List<String> all;
 private final Function<String,String> label;
 Model(List<String> packages,String self,Function<String,String> label) {
  this.label = label;
  all = new ArrayList<>(new HashSet<>(packages));
  all.remove(self);
  all.sort(Comparator.comparing(label,String.CASE_INSENSITIVE_ORDER).thenComparing(Comparator.naturalOrder()));
  for (String p : all) (dock.size()<COLUMNS ? dock : grid).add(p);
 }
 List<String> search(String query) {
  String term = query.trim().toLowerCase(Locale.ROOT);
  List<String> result = new ArrayList<>();
  for (String p : all) if (label.apply(p).toLowerCase(Locale.ROOT).contains(term)) result.add(p);
  return result;
 }
}
