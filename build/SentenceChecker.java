import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import org.languagetool.JLanguageTool;
import org.languagetool.Languages;
import org.languagetool.rules.RuleMatch;

/**
 * Checks each line of the standard input, with the same output format as check_server. For languages which are not in the
 * distribution of LanguageTool and so not in its server, otherwise use lt_check.py.
 *
 * Usage: java -cp (classpath of LanguageTool) SentenceChecker.java (language code)
 */
public class SentenceChecker {
    public static void main(String[] args) throws Exception {
        JLanguageTool languageTool = new JLanguageTool(Languages.getLanguageForShortCode(args[0]));
        BufferedReader reader = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        PrintStream output = new PrintStream(System.out, false, "UTF-8");
        for (String line = reader.readLine(); line != null; line = reader.readLine()) {
            List<String> hits = new ArrayList<>();
            for (RuleMatch match : languageTool.check(line)) {
                List<String> replacements = match.getSuggestedReplacements();
                hits.add("[" + quote(match.getRule().getId()) + ", " + byteLength(line, match.getFromPos()) + ", "
                    + byteLength(line, match.getToPos()) + ", " + quote(replacements.isEmpty() ? "" : replacements.get(0)) + "]");
            }
            output.print("{\"text\": " + quote(line) + ", \"hits\": [" + String.join(", ", hits) + "]}\n");
        }
        output.flush();
    }

    private static int byteLength(String line, int end) {
        return line.substring(0, end).getBytes(StandardCharsets.UTF_8).length;
    }

    private static String quote(String text) {
        StringBuilder quoted = new StringBuilder("\"");
        for (char character : text.toCharArray()) {
            if (character == '"' || character == '\\' || character < ' ') {
                quoted.append(String.format("\\u%04x", (int) character));
            } else {
                quoted.append(character);
            }
        }
        return quoted.append('"').toString();
    }
}
